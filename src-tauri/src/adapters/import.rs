// Importación por arrastrar y soltar: copia lo soltado a la carpeta raíz
// elegida (lo original nunca se toca), extrae zips/rar anidados sin límite
// de profundidad dentro de esa copia, y limpia sobrantes. Las carpetas de
// imágenes sueltas que encuentre se devuelven como pendientes de revisar
// (ver `ImportResult`) en vez de empaquetarlas a ciegas — el empaquetado
// en sí lo hace `ImagePdfBuilder`, desde el frontend, una vez el usuario
// confirma el orden de página. Sin puerto/adaptador propio (como
// `save_screenshot`/`get_setting`): es una operación concreta, no un punto
// de extensión del dominio.
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use walkdir::WalkDir;

const IMAGE_EXTENSIONS: [&str; 6] = ["jpg", "jpeg", "png", "gif", "webp", "bmp"];
const JUNK_EXTENSIONS: [&str; 5] = ["txt", "nfo", "url", "db", "ini"];

fn ext_matches(path: &Path, list: &[&str]) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .map(|e| list.contains(&e.to_ascii_lowercase().as_str()))
        .unwrap_or(false)
}

fn is_image(path: &Path) -> bool {
    ext_matches(path, &IMAGE_EXTENSIONS)
}

fn is_junk(path: &Path) -> bool {
    ext_matches(path, &JUNK_EXTENSIONS)
}

#[derive(PartialEq, Clone, Copy)]
enum ArchiveKind {
    Zip,
    Rar,
    NotAnArchive,
}

/// Por contenido, no por extensión — igual criterio que `archive_reader`
/// (un `.cbr` puede ser RAR real o ZIP renombrado). Un `.cbz`/`.cbr` que sí
/// es un archivo real NO se toca aquí: son formato final ya soportado por
/// el lector, solo se extraen `.zip`/`.rar` sueltos encontrados por encima.
fn sniff_archive_kind(path: &Path) -> Result<ArchiveKind, String> {
    let mut file = fs::File::open(path).map_err(|e| e.to_string())?;
    let mut header = [0u8; 8];
    let read = file.read(&mut header).map_err(|e| e.to_string())?;
    let header = &header[..read];
    if header.starts_with(b"PK\x03\x04") || header.starts_with(b"PK\x05\x06") {
        Ok(ArchiveKind::Zip)
    } else if header.starts_with(b"Rar!\x1a\x07") {
        Ok(ArchiveKind::Rar)
    } else {
        Ok(ArchiveKind::NotAnArchive)
    }
}

fn extract_zip(path: &Path, dest: &Path) -> Result<(), String> {
    let file = fs::File::open(path).map_err(|e| e.to_string())?;
    let mut archive = zip::ZipArchive::new(file).map_err(|e| e.to_string())?;
    archive.extract(dest).map_err(|e| e.to_string())
}

fn extract_rar(path: &Path, dest: &Path) -> Result<(), String> {
    let file = fs::File::open(path).map_err(|e| e.to_string())?;
    let archive = unrar_rs::RarArchive::open(file).map_err(|e| e.to_string())?;
    let names: Vec<String> = archive.entries().map(|entry| entry.name.clone()).collect();
    drop(archive);

    let file = fs::File::open(path).map_err(|e| e.to_string())?;
    let mut archive = unrar_rs::RarArchive::open(file).map_err(|e| e.to_string())?;
    for (index, name) in names.into_iter().enumerate() {
        let mut bytes = Vec::new();
        archive
            .by_index(index)
            .map_err(|e| e.to_string())?
            .copy_to(&mut bytes)
            .map_err(|e| e.to_string())?;
        let out_path = dest.join(&name);
        if let Some(parent) = out_path.parent() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        fs::write(&out_path, &bytes).map_err(|e| e.to_string())?;
    }
    Ok(())
}

fn extract_into_sibling_folder(archive_path: &Path, kind: ArchiveKind) -> Result<PathBuf, String> {
    let dest = archive_path.with_extension("");
    fs::create_dir_all(&dest).map_err(|e| e.to_string())?;
    match kind {
        ArchiveKind::Zip => extract_zip(archive_path, &dest)?,
        ArchiveKind::Rar => extract_rar(archive_path, &dest)?,
        ArchiveKind::NotAnArchive => unreachable!("filtrado antes de llamar"),
    }
    fs::remove_file(archive_path).map_err(|e| e.to_string())?;
    Ok(dest)
}

/// `extract_into_sibling_folder` siempre crea una carpeta nueva con el
/// nombre del zip — necesario cuando el zip venía suelto como lo soltó el
/// usuario (ahí esa carpeta nueva ES la serie), pero redundante cuando el
/// zip ya vivía dentro de una carpeta con sentido propio (ej. "Tomo
/// 03/Tomo 03.zip"): sin colapsar, el escaneo agrupaba por esa carpeta
/// *interior* ("Tomo 03") en vez de por la carpeta que de verdad importa.
/// Sube el contenido extraído un nivel (a la carpeta donde vivía el zip)
/// y borra la carpeta ahora vacía — solo si no choca ningún nombre con lo
/// que ya hubiera ahí, para no sobrescribir nada a ciegas.
fn collapse_if_redundant(extracted_dir: &Path) -> Result<(), String> {
    let Some(parent) = extracted_dir.parent() else {
        return Ok(());
    };
    let entries: Vec<PathBuf> = fs::read_dir(extracted_dir)
        .map_err(|e| e.to_string())?
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .collect();

    // Solo cuando el zip traía UN único elemento dentro: con varios (ej.
    // varias páginas sueltas) colapsar las mezclaría directamente con lo
    // que ya hubiera en el padre, incluido el resto de tomos de la serie.
    let [only_entry] = entries.as_slice() else {
        return Ok(());
    };
    // Una única imagen suelta necesita seguir dentro de su propia carpeta
    // para que `package_loose_image_folders` la reconozca y la empaquete
    // — colapsarla la dejaría suelta junto a otros tomos, sin empaquetar.
    if only_entry.is_file() && is_image(only_entry) {
        return Ok(());
    }
    let Some(name) = only_entry.file_name() else {
        return Ok(());
    };
    if parent.join(name).exists() {
        return Ok(()); // choque de nombre: se deja la carpeta tal cual.
    }

    fs::rename(only_entry, parent.join(name)).map_err(|e| e.to_string())?;
    fs::remove_dir(extracted_dir).map_err(|e| e.to_string())?;
    Ok(())
}

/// Repite hasta que no quede ningún `.zip`/`.rar` suelto — cubre zip dentro
/// de zip dentro de carpeta, sin límite de profundidad fijo.
fn extract_nested_archives(root: &Path) -> Result<(), String> {
    loop {
        let archive_paths: Vec<(PathBuf, ArchiveKind)> = WalkDir::new(root)
            .into_iter()
            .filter_map(|e| e.ok())
            .filter(|e| e.file_type().is_file())
            .filter(|e| ext_matches(e.path(), &["zip", "rar"]))
            .filter_map(|e| {
                let kind = sniff_archive_kind(e.path()).ok()?;
                (kind != ArchiveKind::NotAnArchive).then_some((e.path().to_path_buf(), kind))
            })
            .collect();

        if archive_paths.is_empty() {
            return Ok(());
        }
        for (path, kind) in archive_paths {
            let extracted = extract_into_sibling_folder(&path, kind)?;
            collapse_if_redundant(&extracted)?;
        }
    }
}

fn clean_junk(root: &Path) -> Result<(), String> {
    for entry in WalkDir::new(root).into_iter().filter_map(|e| e.ok()) {
        if entry.file_type().is_file() && is_junk(entry.path()) {
            fs::remove_file(entry.path()).map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

fn is_leaf_image_folder(dir: &Path) -> bool {
    let Ok(entries) = fs::read_dir(dir) else {
        return false;
    };
    let mut has_image = false;
    for entry in entries.filter_map(|e| e.ok()) {
        let Ok(file_type) = entry.file_type() else {
            continue;
        };
        if file_type.is_dir() {
            return false;
        }
        if is_image(&entry.path()) {
            has_image = true;
        }
    }
    has_image
}

/// Cada carpeta "hoja" (sin subcarpetas) que solo tenga imágenes es un
/// tomo candidato a empaquetar en PDF — se devuelven sus rutas sin tocar
/// nada todavía: el frontend las enseña para revisar/reordenar las
/// páginas antes de construir el PDF de verdad (`build_pdfs_from_images`,
/// ya expuesto para la herramienta "Crear PDF desde imágenes"), en vez de
/// empaquetar a ciegas con el único orden que se pudo adivinar por el
/// nombre de archivo.
fn find_loose_image_folders(root: &Path) -> Vec<PathBuf> {
    let mut leaf_dirs: Vec<PathBuf> = WalkDir::new(root)
        .into_iter()
        .filter_map(|e| e.ok())
        .filter(|e| e.file_type().is_dir())
        .map(|e| e.path().to_path_buf())
        .filter(|dir| is_leaf_image_folder(dir))
        .collect();
    leaf_dirs.sort();
    leaf_dirs
}

fn copy_recursive(from: &Path, to: &Path) -> Result<(), String> {
    fs::create_dir_all(to).map_err(|e| e.to_string())?;
    for entry in fs::read_dir(from).map_err(|e| e.to_string())? {
        let entry = entry.map_err(|e| e.to_string())?;
        let from_path = entry.path();
        let to_path = to.join(entry.file_name());
        if entry.file_type().map_err(|e| e.to_string())?.is_dir() {
            copy_recursive(&from_path, &to_path)?;
        } else {
            fs::copy(&from_path, &to_path).map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

/// Resultado de `import_dropped_paths`: `destination_root` ya es una
/// carpeta raíz válida para escanear; `pending_image_groups` son las
/// carpetas de imágenes sueltas encontradas (solo si se pidió
/// empaquetar) que todavía no se han convertido en PDF — quedan
/// pendientes de que el frontend las revise/reordene y las construya una
/// a una con `ImagePdfBuilder::build_pdf`.
pub struct ImportResult {
    pub destination_root: String,
    pub pending_image_groups: Vec<String>,
}

/// Procesa cada ruta soltada (archivo o carpeta) y deja el resultado dentro
/// de `destination_root`. Lo soltado por el usuario nunca se toca: siempre
/// se copia primero, y toda la extracción/limpieza ocurre sobre esa copia —
/// el zip o la carpeta originales quedan intactos donde estaban.
pub fn import_dropped_paths(
    dropped_paths: &[String],
    destination_root: &str,
    pack_images_as_pdf: bool,
) -> Result<ImportResult, String> {
    let dest_root = Path::new(destination_root);
    fs::create_dir_all(dest_root).map_err(|e| e.to_string())?;

    let mut pending_image_groups = Vec::new();

    for dropped in dropped_paths {
        let source = Path::new(dropped);
        let name = source.file_name().ok_or("nombre no válido")?;
        let target = dest_root.join(name);

        let working_dir = if source.is_dir() {
            copy_recursive(source, &target)?;
            target
        } else {
            fs::copy(source, &target).map_err(|e| e.to_string())?;
            match sniff_archive_kind(&target)? {
                // Ya es un archivo final (pdf/cbz/cbr) suelto: la copia ya
                // está en su sitio, nada más que hacer.
                ArchiveKind::NotAnArchive => continue,
                kind => extract_into_sibling_folder(&target, kind)?,
            }
        };

        extract_nested_archives(&working_dir)?;
        clean_junk(&working_dir)?;
        if pack_images_as_pdf {
            pending_image_groups.extend(find_loose_image_folders(&working_dir));
        }
    }

    Ok(ImportResult {
        destination_root: destination_root.to_string(),
        pending_image_groups: pending_image_groups
            .into_iter()
            .map(|p| p.to_string_lossy().to_string())
            .collect(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::adapters::fs_scanner::FsScanner;
    use crate::ports::LibraryScanner;
    use std::io::Write;

    fn write_fake_jpeg(path: &Path, width: u32, height: u32) {
        let img = image::RgbImage::from_pixel(width, height, image::Rgb([200, 120, 60]));
        img.save(path).unwrap();
    }

    fn write_zip(path: &Path, entries: &[(&str, &[u8])]) {
        let file = fs::File::create(path).unwrap();
        let mut writer = zip::ZipWriter::new(file);
        let options = zip::write::SimpleFileOptions::default();
        for (name, bytes) in entries {
            writer.start_file(*name, options).unwrap();
            writer.write_all(bytes).unwrap();
        }
        writer.finish().unwrap();
    }

    #[test]
    fn extracts_nested_zips_packages_images_and_cleans_junk() {
        let staging = tempfile::tempdir().unwrap();
        let dropped = staging.path().join("Mi serie");
        fs::create_dir_all(&dropped).unwrap();

        // Tomo 1: zip con un PDF ya empaquetado (no se toca) + un .nfo sobrante.
        fs::write(dropped.join("Tomo 1.pdf"), b"%PDF-1.4 fake").unwrap();
        fs::write(dropped.join("leeme.nfo"), b"info sobrante").unwrap();

        // Tomo 2: zip que contiene a su vez otro zip (anidado).
        let inner_dir = staging.path().join("_inner_build");
        fs::create_dir_all(&inner_dir).unwrap();
        write_fake_jpeg(&inner_dir.join("p1.jpg"), 10, 10);
        write_fake_jpeg(&inner_dir.join("p2.jpg"), 10, 10);
        let inner_zip = staging.path().join("Tomo 2.zip");
        write_zip(
            &inner_zip,
            &[
                ("p1.jpg", &fs::read(inner_dir.join("p1.jpg")).unwrap()),
                ("p2.jpg", &fs::read(inner_dir.join("p2.jpg")).unwrap()),
            ],
        );
        let outer_zip_path = dropped.join("Tomo 2 - exterior.zip");
        write_zip(
            &outer_zip_path,
            &[("Tomo 2.zip", &fs::read(&inner_zip).unwrap())],
        );

        let destination = staging.path().join("destino");
        let result = import_dropped_paths(
            &[dropped.to_str().unwrap().to_string()],
            destination.to_str().unwrap(),
            true,
        )
        .unwrap();

        assert_eq!(result.destination_root, destination.to_str().unwrap());
        let final_dir = destination.join("Mi serie");
        assert!(final_dir.join("Tomo 1.pdf").exists());
        assert!(
            !final_dir.join("leeme.nfo").exists(),
            "el .nfo sobrante debía borrarse"
        );

        // El zip exterior ("Tomo 2 - exterior.zip") solo envolvía un único
        // elemento (el zip interior "Tomo 2.zip"), así que esa carpeta
        // intermedia se colapsa (ver `collapse_if_redundant`) y el zip
        // interior queda directo en la serie — pero sus imágenes NO se
        // empaquetan solas: quedan como carpeta pendiente de revisar.
        let image_dir = final_dir.join("Tomo 2");
        assert!(
            image_dir.join("p1.jpg").exists() && image_dir.join("p2.jpg").exists(),
            "las imágenes del zip anidado no quedaron donde se esperaba"
        );
        assert_eq!(
            result.pending_image_groups,
            vec![image_dir.to_str().unwrap().to_string()]
        );

        // No debe quedar ningún .zip/.rar suelto en el resultado final.
        let leftover_archives = WalkDir::new(&final_dir)
            .into_iter()
            .filter_map(|e| e.ok())
            .filter(|e| e.file_type().is_file())
            .filter(|e| ext_matches(e.path(), &["zip", "rar"]))
            .count();
        assert_eq!(leftover_archives, 0);

        // Lo soltado por el usuario no se toca: la carpeta original sigue
        // intacta con el zip anidado tal cual estaba.
        assert!(
            outer_zip_path.exists(),
            "el zip original no debía tocarse, solo su copia"
        );
        assert!(dropped.join("Tomo 1.pdf").exists());
    }

    #[test]
    fn leaves_loose_images_untouched_when_pdf_packaging_is_declined() {
        let staging = tempfile::tempdir().unwrap();
        let dropped = staging.path().join("Serie suelta");
        fs::create_dir_all(&dropped).unwrap();
        write_fake_jpeg(&dropped.join("p1.jpg"), 10, 10);

        let destination = staging.path().join("destino");
        import_dropped_paths(
            &[dropped.to_str().unwrap().to_string()],
            destination.to_str().unwrap(),
            false,
        )
        .unwrap();

        assert!(destination.join("Serie suelta").join("p1.jpg").exists());
        assert!(!destination.join("Serie suelta").join("p1.pdf").exists());
        assert!(
            dropped.join("p1.jpg").exists(),
            "el original no debía tocarse"
        );
    }

    #[test]
    fn imports_a_single_zip_file_dropped_directly_not_inside_a_folder() {
        let staging = tempfile::tempdir().unwrap();
        let zip_path = staging.path().join("Tomo suelto.zip");
        write_zip(&zip_path, &[("Tomo 1.pdf", b"%PDF-1.4 fake")]);

        let destination = staging.path().join("destino");
        let result = import_dropped_paths(
            &[zip_path.to_str().unwrap().to_string()],
            destination.to_str().unwrap(),
            true,
        )
        .unwrap();

        assert_eq!(result.destination_root, destination.to_str().unwrap());
        assert!(destination.join("Tomo suelto").join("Tomo 1.pdf").exists());
        assert!(zip_path.exists(), "el zip original no debía tocarse");
    }

    #[test]
    fn imports_a_single_already_final_file_dropped_directly() {
        let staging = tempfile::tempdir().unwrap();
        let pdf_path = staging.path().join("Tomo ya listo.pdf");
        fs::write(&pdf_path, b"%PDF-1.4 fake").unwrap();

        let destination = staging.path().join("destino");
        import_dropped_paths(
            &[pdf_path.to_str().unwrap().to_string()],
            destination.to_str().unwrap(),
            true,
        )
        .unwrap();

        assert!(destination.join("Tomo ya listo.pdf").exists());
        assert!(pdf_path.exists(), "el original debía copiarse, no moverse");
    }

    #[test]
    fn extracts_several_sibling_zips_packed_inside_one_outer_zip() {
        // Caso real reportado: un zip que trae VARIOS tomos sueltos dentro
        // (no un zip anidado dentro de otro uno a uno, sino varios
        // hermanos al mismo nivel) — cada uno con sus propias imágenes.
        let staging = tempfile::tempdir().unwrap();

        let tomo_a_zip = staging.path().join("_a.zip");
        write_zip(
            &tomo_a_zip,
            &[("pa1.jpg", &png_bytes()), ("pa2.jpg", &png_bytes())],
        );
        let tomo_b_zip = staging.path().join("_b.zip");
        write_zip(&tomo_b_zip, &[("pb1.jpg", &png_bytes())]);

        let outer_zip = staging.path().join("Serie con varios tomos.zip");
        write_zip(
            &outer_zip,
            &[
                ("Tomo A.zip", &fs::read(&tomo_a_zip).unwrap()),
                ("Tomo B.zip", &fs::read(&tomo_b_zip).unwrap()),
            ],
        );

        let destination = staging.path().join("destino");
        let result = import_dropped_paths(
            &[outer_zip.to_str().unwrap().to_string()],
            destination.to_str().unwrap(),
            true,
        )
        .unwrap();

        let final_dir = destination.join("Serie con varios tomos");
        assert!(
            final_dir.join("Tomo A").join("pa1.jpg").exists(),
            "faltan las imágenes del tomo A"
        );
        assert!(
            final_dir.join("Tomo B").join("pb1.jpg").exists(),
            "faltan las imágenes del tomo B"
        );
        // Ambos quedan como pendientes de revisar, ninguno se empaqueta solo.
        assert_eq!(
            result.pending_image_groups,
            vec![
                final_dir.join("Tomo A").to_str().unwrap().to_string(),
                final_dir.join("Tomo B").to_str().unwrap().to_string(),
            ]
        );
        let leftover_archives = WalkDir::new(&final_dir)
            .into_iter()
            .filter_map(|e| e.ok())
            .filter(|e| e.file_type().is_file())
            .filter(|e| ext_matches(e.path(), &["zip", "rar"]))
            .count();
        assert_eq!(leftover_archives, 0);
        assert!(outer_zip.exists(), "el zip original no debía tocarse");
    }

    #[test]
    fn imports_several_dropped_paths_in_a_single_call() {
        let staging = tempfile::tempdir().unwrap();

        let dropped_one = staging.path().join("Serie uno");
        fs::create_dir_all(&dropped_one).unwrap();
        fs::write(dropped_one.join("Tomo 1.pdf"), b"%PDF-1.4 fake").unwrap();

        let dropped_two = staging.path().join("Serie dos");
        fs::create_dir_all(&dropped_two).unwrap();
        fs::write(dropped_two.join("Tomo 1.pdf"), b"%PDF-1.4 fake").unwrap();

        let destination = staging.path().join("destino");
        import_dropped_paths(
            &[
                dropped_one.to_str().unwrap().to_string(),
                dropped_two.to_str().unwrap().to_string(),
            ],
            destination.to_str().unwrap(),
            true,
        )
        .unwrap();

        assert!(destination.join("Serie uno").join("Tomo 1.pdf").exists());
        assert!(destination.join("Serie dos").join("Tomo 1.pdf").exists());
        assert!(
            dropped_one.join("Tomo 1.pdf").exists(),
            "el original no debía tocarse"
        );
        assert!(
            dropped_two.join("Tomo 1.pdf").exists(),
            "el original no debía tocarse"
        );
    }

    /// Caso real reportado: "Serie/Tomo N/Tomo N.zip" (una subcarpeta por
    /// tomo, cada una con su propio zip) debía caer como UNA serie con
    /// varios tomos, no como una serie nueva por cada subcarpeta. Prueba
    /// el import y el escaneo posterior juntos, tal como los encadena la
    /// app de verdad.
    #[test]
    fn imported_per_tomo_subfolders_with_zips_scan_as_one_series() {
        let staging = tempfile::tempdir().unwrap();
        let dropped = staging.path().join("Vagabond");
        for n in 1..=3 {
            let tomo_dir = dropped.join(format!("Tomo {n}"));
            fs::create_dir_all(&tomo_dir).unwrap();
            write_zip(
                &tomo_dir.join(format!("Tomo {n}.zip")),
                &[(&format!("Tomo {n}.pdf"), b"%PDF-1.4 fake")],
            );
        }

        let destination = staging.path().join("destino");
        import_dropped_paths(
            &[dropped.to_str().unwrap().to_string()],
            destination.to_str().unwrap(),
            true,
        )
        .unwrap();

        let result = FsScanner.scan(destination.to_str().unwrap()).unwrap();

        assert_eq!(
            result.len(),
            1,
            "debía agruparse en una única serie, no una por tomo"
        );
        assert_eq!(result[0].0.name, "Vagabond");
        assert_eq!(result[0].1.len(), 3);
    }

    /// Caso límite del mismo bug: una serie con un único tomo metido en su
    /// propia subcarpeta con zip — debía quedar como "Oyasumi Punpun", no
    /// agrupada bajo la carpeta interior creada por la extracción.
    #[test]
    fn imported_single_tomo_in_its_own_subfolder_scans_with_the_right_series_name() {
        let staging = tempfile::tempdir().unwrap();
        let dropped = staging.path().join("Oyasumi Punpun");
        let tomo_dir = dropped.join("Tomo 1");
        fs::create_dir_all(&tomo_dir).unwrap();
        write_zip(
            &tomo_dir.join("Tomo 1.zip"),
            &[("Tomo 1.pdf", b"%PDF-1.4 fake")],
        );

        let destination = staging.path().join("destino");
        import_dropped_paths(
            &[dropped.to_str().unwrap().to_string()],
            destination.to_str().unwrap(),
            true,
        )
        .unwrap();

        let result = FsScanner.scan(destination.to_str().unwrap()).unwrap();

        assert_eq!(result.len(), 1);
        assert_eq!(result[0].0.name, "Oyasumi Punpun");
        assert_eq!(result[0].1.len(), 1);
    }

    /// Otro borde del mismo bug: una carpeta de imágenes sueltas soltada
    /// directamente (sin subcarpetas) se empaquetaba como un PDF sibling
    /// de ella misma — es decir, un nivel por encima, perdiendo su propio
    /// nombre como serie (quedaba agrupada bajo el nombre de la carpeta
    /// de destino entera). El PDF debe quedarse dentro, no subir un nivel.
    #[test]
    fn packages_a_flat_dropped_image_folder_keeping_its_own_name_as_series() {
        use crate::adapters::pdf_builder::ImagePdfBuilder;
        use crate::ports::PdfBuilder;

        let staging = tempfile::tempdir().unwrap();
        let dropped = staging.path().join("Kingdom - sin empaquetar");
        fs::create_dir_all(&dropped).unwrap();
        write_fake_jpeg(&dropped.join("p1.jpg"), 10, 10);
        write_fake_jpeg(&dropped.join("p2.jpg"), 10, 10);

        let destination = staging.path().join("destino");
        let result = import_dropped_paths(
            &[dropped.to_str().unwrap().to_string()],
            destination.to_str().unwrap(),
            true,
        )
        .unwrap();

        // La propia carpeta soltada es la carpeta "hoja" de imágenes (no
        // hay ningún nivel por encima donde perder su nombre) — queda
        // pendiente de revisar, no se empaqueta sola.
        let group_dir = destination.join("Kingdom - sin empaquetar");
        assert_eq!(
            result.pending_image_groups,
            vec![group_dir.to_str().unwrap().to_string()]
        );

        // Simula lo que hace el frontend tras revisar/reordenar: construir
        // el PDF con el nombre de la propia carpeta.
        let images = ImagePdfBuilder
            .list_images(group_dir.to_str().unwrap())
            .unwrap();
        ImagePdfBuilder
            .build_pdf(
                group_dir.to_str().unwrap(),
                "Kingdom - sin empaquetar",
                &images,
            )
            .unwrap();
        for image in &images {
            fs::remove_file(group_dir.join(image)).unwrap();
        }

        let scanned = FsScanner.scan(destination.to_str().unwrap()).unwrap();

        assert_eq!(scanned.len(), 1);
        assert_eq!(scanned[0].0.name, "Kingdom - sin empaquetar");
        assert_eq!(scanned[0].1.len(), 1);
    }

    /// Caso real de `e2e/fixtures/.../03-carpeta-de-carpetas-con-zip`: una
    /// serie con sus tomos en subcarpetas propias, donde algunos zips son
    /// formatos finales (colapsan solos) y OTRO trae solo fotos sueltas
    /// (queda pendiente de revisar, anidado un nivel más porque el zip no
    /// colapsa con varias entradas dentro). Tras construir su PDF y borrar
    /// las fotos — lo que hace el frontend una vez se confirma el orden —
    /// ese tomo también debe agruparse bajo la serie, no quedarse suelto
    /// bajo el nombre de su subcarpeta intermedia.
    #[test]
    fn mixed_per_tomo_subfolders_with_one_image_zip_group_under_the_same_series() {
        use crate::adapters::pdf_builder::ImagePdfBuilder;
        use crate::ports::PdfBuilder;

        let staging = tempfile::tempdir().unwrap();
        let dropped = staging.path().join("Vagabond");
        let tomo1 = dropped.join("Tomo 1");
        fs::create_dir_all(&tomo1).unwrap();
        write_zip(
            &tomo1.join("Tomo 1.zip"),
            &[("Tomo 1.pdf", b"%PDF-1.4 fake")],
        );

        let tomo2 = dropped.join("Tomo 2");
        fs::create_dir_all(&tomo2).unwrap();
        write_zip(
            &tomo2.join("Tomo 2.zip"),
            &[("Tomo 2.cbz", b"PK\x03\x04fake")],
        );

        let tomo3 = dropped.join("Tomo 3");
        fs::create_dir_all(&tomo3).unwrap();
        let real_jpeg_path = staging.path().join("real.jpg");
        write_fake_jpeg(&real_jpeg_path, 10, 10);
        let real_jpeg_bytes = fs::read(&real_jpeg_path).unwrap();
        write_zip(
            &tomo3.join("Tomo 3.zip"),
            &[
                ("p1.jpg", real_jpeg_bytes.as_slice()),
                ("p2.jpg", real_jpeg_bytes.as_slice()),
                ("p3.jpg", real_jpeg_bytes.as_slice()),
            ],
        );

        let destination = staging.path().join("destino");
        let result = import_dropped_paths(
            &[dropped.to_str().unwrap().to_string()],
            destination.to_str().unwrap(),
            true,
        )
        .unwrap();

        assert_eq!(result.pending_image_groups.len(), 1);
        for group_path in &result.pending_image_groups {
            let group_dir = Path::new(group_path);
            let name = group_dir.file_name().unwrap().to_str().unwrap().to_string();
            let images = ImagePdfBuilder.list_images(group_path).unwrap();
            ImagePdfBuilder
                .build_pdf(group_path, &name, &images)
                .unwrap();
            for image in &images {
                fs::remove_file(group_dir.join(image)).unwrap();
            }
        }

        let scanned = FsScanner.scan(destination.to_str().unwrap()).unwrap();

        assert_eq!(scanned.len(), 1, "debía agruparse en una única serie");
        assert_eq!(scanned[0].0.name, "Vagabond");
        assert_eq!(scanned[0].1.len(), 3);
    }

    fn png_bytes() -> Vec<u8> {
        let mut buf = Vec::new();
        let img = image::RgbImage::from_pixel(10, 10, image::Rgb([200, 120, 60]));
        image::DynamicImage::ImageRgb8(img)
            .write_to(
                &mut std::io::Cursor::new(&mut buf),
                image::ImageOutputFormat::Png,
            )
            .unwrap();
        buf
    }

    /// Lo que trae el tomo al final de la cadena de carpetas/zip.
    enum Leaf {
        /// Ya es un formato final (no se toca): la extensión decide si
        /// el escáner lo reconoce como PDF o como zip (`.cbz`).
        FinalFile(&'static str),
        /// Imágenes sueltas (2, de ese formato) que hay que empaquetar.
        Images(&'static str),
    }

    /// Construye `series_dir/<contenedores de paso>.../tomo` con `depth`
    /// niveles de carpeta "de paso" antes del zip (0 = sin zip, el tomo
    /// vive suelto directo en `series_dir`).
    fn place_leaf(series_dir: &Path, depth: u8, leaf: &Leaf) {
        let tomo_dir = (0..depth).fold(series_dir.to_path_buf(), |acc, i| {
            acc.join(format!("nivel-{i}"))
        });
        fs::create_dir_all(&tomo_dir).unwrap();

        match leaf {
            Leaf::FinalFile(ext) => {
                // Un `.cbz` lo reconoce el escáner por los magic bytes de
                // zip de verdad (no por la extensión) — un PNG ahí
                // dentro haría que `sniff_format` lo ignorase entero.
                let bytes: Vec<u8> = if *ext == "pdf" {
                    b"%PDF-1.4 fake".to_vec()
                } else {
                    let mut buf = Vec::new();
                    {
                        let mut writer = zip::ZipWriter::new(std::io::Cursor::new(&mut buf));
                        writer
                            .start_file("page1.jpg", zip::write::SimpleFileOptions::default())
                            .unwrap();
                        writer.write_all(&png_bytes()).unwrap();
                        writer.finish().unwrap();
                    }
                    buf
                };
                let final_path = tomo_dir.join(format!("Tomo 1.{ext}"));
                if depth == 0 {
                    fs::write(&final_path, &bytes).unwrap();
                } else {
                    // El fichero final va DENTRO de un zip con ese mismo
                    // nombre — así se prueba que extraerlo no introduce
                    // una carpeta de más (`collapse_if_redundant`).
                    write_zip(
                        &tomo_dir.join("Tomo 1.zip"),
                        &[(&format!("Tomo 1.{ext}"), &bytes)],
                    );
                }
            }
            Leaf::Images(ext) => {
                if depth == 0 {
                    write_fake_jpeg(&tomo_dir.join(format!("p1.{ext}")), 10, 10);
                    write_fake_jpeg(&tomo_dir.join(format!("p2.{ext}")), 10, 10);
                } else {
                    let staging = tempfile::tempdir().unwrap();
                    write_fake_jpeg(&staging.path().join(format!("p1.{ext}")), 10, 10);
                    write_fake_jpeg(&staging.path().join(format!("p2.{ext}")), 10, 10);
                    write_zip(
                        &tomo_dir.join("Tomo 1.zip"),
                        &[
                            (
                                &format!("p1.{ext}"),
                                &fs::read(staging.path().join(format!("p1.{ext}"))).unwrap(),
                            ),
                            (
                                &format!("p2.{ext}"),
                                &fs::read(staging.path().join(format!("p2.{ext}"))).unwrap(),
                            ),
                        ],
                    );
                }
            }
        }
    }

    /// Matriz combinatoria: profundidad de carpetas de paso antes del
    /// zip (0, 1 y 2 niveles) × formato final del tomo (pdf, cbz, y
    /// fotos sueltas en cada tipo soportado). Para cada combinación,
    /// debe caer como UNA serie (el nombre de la carpeta soltada), con
    /// un único tomo dentro, sin zips sobrantes.
    #[test]
    fn scans_correctly_across_nesting_depths_and_leaf_formats() {
        use crate::adapters::pdf_builder::ImagePdfBuilder;
        use crate::ports::PdfBuilder;

        let leaves = [
            Leaf::FinalFile("pdf"),
            Leaf::FinalFile("cbz"),
            Leaf::Images("jpg"),
            Leaf::Images("png"),
            Leaf::Images("gif"),
            Leaf::Images("webp"),
            Leaf::Images("bmp"),
        ];

        for depth in 0..=2u8 {
            for leaf in &leaves {
                let staging = tempfile::tempdir().unwrap();
                let dropped = staging.path().join("Mi Serie");
                place_leaf(&dropped, depth, leaf);

                let destination = staging.path().join("destino");
                let import_result = import_dropped_paths(
                    &[dropped.to_str().unwrap().to_string()],
                    destination.to_str().unwrap(),
                    true,
                )
                .unwrap_or_else(|e| panic!("depth={depth}: import falló: {e}"));

                // Los tomos de fotos quedan pendientes de revisar, no se
                // empaquetan solos — simula aquí lo que haría el frontend
                // tras confirmar el orden, para poder seguir comprobando
                // el escaneo final igual que con los formatos finales.
                if matches!(leaf, Leaf::Images(_)) {
                    assert_eq!(
                        import_result.pending_image_groups.len(),
                        1,
                        "depth={depth}: debía detectarse exactamente un grupo de fotos sueltas"
                    );
                    let group_dir = Path::new(&import_result.pending_image_groups[0]);
                    let group_name = group_dir.file_name().unwrap().to_str().unwrap().to_string();
                    let images = ImagePdfBuilder
                        .list_images(group_dir.to_str().unwrap())
                        .unwrap();
                    ImagePdfBuilder
                        .build_pdf(group_dir.to_str().unwrap(), &group_name, &images)
                        .unwrap();
                    for image in &images {
                        fs::remove_file(group_dir.join(image)).unwrap();
                    }
                } else {
                    assert!(
                        import_result.pending_image_groups.is_empty(),
                        "depth={depth}: un formato final no debía detectarse como pendiente"
                    );
                }

                let result = FsScanner
                    .scan(destination.to_str().unwrap())
                    .unwrap_or_else(|e| panic!("depth={depth}: escaneo falló: {e}"));

                assert_eq!(
                    result.len(),
                    1,
                    "depth={depth}: debía caer como una única serie"
                );
                assert_eq!(
                    result[0].0.name, "Mi Serie",
                    "depth={depth}: la serie debía llamarse como la carpeta soltada"
                );
                assert_eq!(
                    result[0].1.len(),
                    1,
                    "depth={depth}: debía haber exactamente un tomo"
                );

                let leftover_archives = WalkDir::new(&destination)
                    .into_iter()
                    .filter_map(|e| e.ok())
                    .filter(|e| e.file_type().is_file())
                    .filter(|e| ext_matches(e.path(), &["zip", "rar"]))
                    .count();
                assert_eq!(
                    leftover_archives, 0,
                    "depth={depth}: no debía quedar ningún zip/rar suelto"
                );
            }
        }
    }
}
