// Importación por arrastrar y soltar: extrae zips/rar anidados sin límite
// de profundidad, limpia sobrantes, opcionalmente empaqueta carpetas de
// imágenes sueltas en PDF (reutilizando `ImagePdfBuilder`), y mueve el
// resultado final a la carpeta raíz elegida. Sin puerto/adaptador propio
// (como `save_screenshot`/`get_setting`): es una operación concreta, no un
// punto de extensión del dominio.
use crate::adapters::pdf_builder::ImagePdfBuilder;
use crate::ports::PdfBuilder;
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
            extract_into_sibling_folder(&path, kind)?;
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

/// Cada carpeta "hoja" (sin subcarpetas) que solo tenga imágenes se
/// convierte en un único PDF hermano (mismo nombre que la carpeta) — de
/// más profunda a menos profunda, para no invalidar el recorrido al ir
/// vaciando carpetas.
fn package_loose_image_folders(root: &Path) -> Result<(), String> {
    let mut leaf_dirs: Vec<PathBuf> = WalkDir::new(root)
        .into_iter()
        .filter_map(|e| e.ok())
        .filter(|e| e.file_type().is_dir())
        .map(|e| e.path().to_path_buf())
        .filter(|dir| is_leaf_image_folder(dir))
        .collect();
    leaf_dirs.sort_by_key(|p| std::cmp::Reverse(p.components().count()));

    for dir in leaf_dirs {
        let dir_str = dir.to_str().ok_or("ruta no válida (UTF-8)")?;
        let images = ImagePdfBuilder.list_images(dir_str)?;
        if images.is_empty() {
            continue;
        }
        let group_name = dir
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("tomo")
            .to_string();
        let pdf_path = ImagePdfBuilder.build_pdf(dir_str, &group_name, &images)?;

        let final_path = dir.with_extension("pdf");
        fs::rename(&pdf_path, &final_path).map_err(|e| e.to_string())?;
        fs::remove_dir_all(&dir).map_err(|e| e.to_string())?;
    }
    Ok(())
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

/// `fs::rename` falla entre discos distintos en Windows (típico: descargas
/// en C:, biblioteca en D:) — si falla, copia y borra el origen en vez de
/// dar un error.
fn move_path(from: &Path, to: &Path) -> Result<(), String> {
    if fs::rename(from, to).is_ok() {
        return Ok(());
    }
    if from.is_dir() {
        copy_recursive(from, to)?;
        fs::remove_dir_all(from).map_err(|e| e.to_string())?;
    } else {
        fs::copy(from, to).map_err(|e| e.to_string())?;
        fs::remove_file(from).map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// Procesa cada ruta soltada (archivo o carpeta) y la deja dentro de
/// `destination_root`. Devuelve `destination_root` tal cual, para que el
/// frontend lo escanee igual que cualquier otra carpeta raíz.
pub fn import_dropped_paths(
    dropped_paths: &[String],
    destination_root: &str,
    pack_images_as_pdf: bool,
) -> Result<String, String> {
    let dest_root = Path::new(destination_root);
    fs::create_dir_all(dest_root).map_err(|e| e.to_string())?;

    for dropped in dropped_paths {
        let source = Path::new(dropped);

        let working_dir = if source.is_dir() {
            source.to_path_buf()
        } else {
            match sniff_archive_kind(source)? {
                ArchiveKind::NotAnArchive => {
                    // Un único archivo final (pdf/cbz/cbr) suelto: se mueve
                    // directo, sin carpeta intermedia.
                    let name = source.file_name().ok_or("nombre de archivo no válido")?;
                    move_path(source, &dest_root.join(name))?;
                    continue;
                }
                kind => extract_into_sibling_folder(source, kind)?,
            }
        };

        extract_nested_archives(&working_dir)?;
        clean_junk(&working_dir)?;
        if pack_images_as_pdf {
            package_loose_image_folders(&working_dir)?;
        }

        let name = working_dir
            .file_name()
            .ok_or("nombre de carpeta no válido")?;
        move_path(&working_dir, &dest_root.join(name))?;
    }

    Ok(destination_root.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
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

        assert_eq!(result, destination.to_str().unwrap());
        let final_dir = destination.join("Mi serie");
        assert!(final_dir.join("Tomo 1.pdf").exists());
        assert!(
            !final_dir.join("leeme.nfo").exists(),
            "el .nfo sobrante debía borrarse"
        );

        // El zip exterior se extrajo en "Tomo 2 - exterior/", que a su vez
        // contenía "Tomo 2.zip" — tras extraer ese anidado y empaquetar las
        // imágenes sueltas, debe quedar "Tomo 2 - exterior/Tomo 2.pdf".
        let nested_pdf = final_dir.join("Tomo 2 - exterior").join("Tomo 2.pdf");
        assert!(
            nested_pdf.exists(),
            "el pdf del zip anidado no se generó donde se esperaba"
        );
        assert!(fs::read(&nested_pdf).unwrap().starts_with(b"%PDF"));

        // No debe quedar ningún .zip/.rar suelto en el resultado final.
        let leftover_archives = WalkDir::new(&final_dir)
            .into_iter()
            .filter_map(|e| e.ok())
            .filter(|e| e.file_type().is_file())
            .filter(|e| ext_matches(e.path(), &["zip", "rar"]))
            .count();
        assert_eq!(leftover_archives, 0);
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

        assert_eq!(result, destination.to_str().unwrap());
        assert!(destination.join("Tomo suelto").join("Tomo 1.pdf").exists());
        assert!(!zip_path.exists(), "el zip original debía desaparecer");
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
        assert!(!pdf_path.exists(), "el original debía moverse, no copiarse");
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
        import_dropped_paths(
            &[outer_zip.to_str().unwrap().to_string()],
            destination.to_str().unwrap(),
            true,
        )
        .unwrap();

        let final_dir = destination.join("Serie con varios tomos");
        assert!(
            final_dir.join("Tomo A.pdf").exists(),
            "falta el pdf del tomo A"
        );
        assert!(
            final_dir.join("Tomo B.pdf").exists(),
            "falta el pdf del tomo B"
        );
        let leftover_archives = WalkDir::new(&final_dir)
            .into_iter()
            .filter_map(|e| e.ok())
            .filter(|e| e.file_type().is_file())
            .filter(|e| ext_matches(e.path(), &["zip", "rar"]))
            .count();
        assert_eq!(leftover_archives, 0);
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
}
