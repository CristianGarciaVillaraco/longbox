use crate::domain::series::Series;
use crate::domain::title::{FileFormat, ReadingDirection, Title};
use crate::ports::LibraryScanner;
use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};
use walkdir::WalkDir;

pub struct FsScanner;

const CANDIDATE_EXTENSIONS: [&str; 5] = ["pdf", "cbr", "cbz", "rar", "zip"];

/// Detecta el formato real por los primeros bytes del archivo — nunca por
/// la extensión, porque un .cbr puede ser RAR real o un ZIP renombrado.
fn sniff_format(path: &Path) -> Option<FileFormat> {
    let mut file = File::open(path).ok()?;
    let mut header = [0u8; 8];
    let read = file.read(&mut header).ok()?;
    let header = &header[..read];

    if header.starts_with(b"%PDF") {
        Some(FileFormat::Pdf)
    } else if header.starts_with(b"PK\x03\x04") || header.starts_with(b"PK\x05\x06") {
        Some(FileFormat::Zip)
    } else if header.starts_with(b"Rar!\x1a\x07") {
        Some(FileFormat::Rar)
    } else {
        None
    }
}

/// Primer número que aparece en el nombre de archivo, usado como pista de
/// volumen y como clave de orden natural (evita que "10" ordene antes que
/// "2").
fn extract_leading_number(stem: &str) -> Option<u32> {
    let mut digits = String::new();
    let mut started = false;
    for ch in stem.chars() {
        if ch.is_ascii_digit() {
            digits.push(ch);
            started = true;
        } else if started {
            break;
        }
    }
    if digits.is_empty() {
        None
    } else {
        digits.parse().ok()
    }
}

/// Sube desde la carpeta inmediata de un archivo mientras cada nivel sea
/// un simple "contenedor de paso" (un único elemento dentro, sin más
/// hermanos) — cubre el patrón real "Serie/Tomo 01/Tomo 01.pdf" (una
/// subcarpeta por tomo), que si no se trataría como una serie nueva por
/// cada tomo. Nunca sube más allá de un hijo directo de `root`: eso
/// evita que una serie con un único tomo (sin hermanos a su propio
/// nivel) termine agrupada bajo la raíz entera del escaneo.
fn series_grouping_folder(file_parent: &Path, root: &Path) -> PathBuf {
    let mut current = file_parent.to_path_buf();
    loop {
        if current == root {
            return current;
        }
        let Some(parent) = current.parent() else {
            return current;
        };
        if parent == root {
            return current;
        }
        let Ok(mut entries) = fs::read_dir(&current) else {
            return current;
        };
        let is_single_entry = entries.next().is_some() && entries.next().is_none();
        if !is_single_entry {
            return current;
        }
        current = parent.to_path_buf();
    }
}

fn has_candidate_extension(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .map(|e| CANDIDATE_EXTENSIONS.contains(&e.to_ascii_lowercase().as_str()))
        .unwrap_or(false)
}

impl LibraryScanner for FsScanner {
    fn scan(&self, root_path: &str) -> Result<Vec<(Series, Vec<Title>)>, String> {
        let root = Path::new(root_path);
        if !root.is_dir() {
            return Err(format!("{root_path} no es una carpeta válida"));
        }

        // La carpeta inmediata que contiene cada archivo es la serie
        // candidata; el usuario confirma/corrige esto en la UI, nunca se
        // persiste directamente.
        let mut by_series_dir: BTreeMap<String, Vec<Title>> = BTreeMap::new();

        for entry in WalkDir::new(root).into_iter().filter_map(|e| e.ok()) {
            if !entry.file_type().is_file() || !has_candidate_extension(entry.path()) {
                continue;
            }
            let path = entry.path();
            let Some(format) = sniff_format(path) else {
                continue;
            };
            let Some(parent) = path.parent() else {
                continue;
            };

            let original_filename = entry.file_name().to_string_lossy().to_string();
            let stem = path
                .file_stem()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_else(|| original_filename.clone());
            let volume_number = extract_leading_number(&stem);
            let series_key = series_grouping_folder(parent, root)
                .to_string_lossy()
                .to_string();

            let title = Title {
                id: path.to_string_lossy().to_string(),
                series_id: series_key.clone(),
                file_path: path.to_string_lossy().to_string(),
                file_format: format,
                original_filename,
                display_title: stem,
                volume_number,
                reading_direction: ReadingDirection::LeftToRight,
                position: 0,
            };

            by_series_dir.entry(series_key).or_default().push(title);
        }

        let mut result: Vec<(Series, Vec<Title>)> = by_series_dir
            .into_iter()
            .map(|(series_dir, mut titles)| {
                titles.sort_by(|a, b| match (a.volume_number, b.volume_number) {
                    (Some(x), Some(y)) => x
                        .cmp(&y)
                        .then_with(|| a.original_filename.cmp(&b.original_filename)),
                    (Some(_), None) => std::cmp::Ordering::Less,
                    (None, Some(_)) => std::cmp::Ordering::Greater,
                    (None, None) => a.original_filename.cmp(&b.original_filename),
                });
                for (index, title) in titles.iter_mut().enumerate() {
                    title.position = index as u32;
                }

                let name = Path::new(&series_dir)
                    .file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_else(|| series_dir.clone());

                (
                    Series {
                        id: series_dir,
                        name,
                        display_order: 0,
                        cover: None,
                    },
                    titles,
                )
            })
            .collect();

        result.sort_by_key(|(a, _)| a.name.to_lowercase());
        for (index, (series, _)) in result.iter_mut().enumerate() {
            series.display_order = index as i32;
        }

        Ok(result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::io::Write;

    fn write_file(path: &Path, bytes: &[u8]) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        let mut file = File::create(path).unwrap();
        file.write_all(bytes).unwrap();
    }

    #[test]
    fn groups_by_parent_folder_and_sorts_numerically() {
        let dir = tempfile::tempdir().unwrap();
        let series_dir = dir.path().join("bersek manga");

        write_file(
            &series_dir.join("Berserk - Tomo 2 - Absorbiendo Mangas.pdf"),
            b"%PDF-1.4 fake",
        );
        write_file(
            &series_dir.join("Berserk - Tomo 10 - Absorbiendo Mangas.pdf"),
            b"%PDF-1.4 fake",
        );
        write_file(
            &series_dir.join("Berserk - Tomo 37 (#325-333).cbr"),
            b"Rar!\x1a\x07\x00fake",
        );
        // Archivo que no es ni PDF ni RAR/ZIP reconocible: se ignora.
        write_file(&series_dir.join("portada.jpg"), b"\xff\xd8\xff\xe0fake");

        let scanner = FsScanner;
        let result = scanner.scan(dir.path().to_str().unwrap()).unwrap();

        assert_eq!(result.len(), 1);
        let (series, titles) = &result[0];
        assert_eq!(series.name, "bersek manga");
        assert_eq!(titles.len(), 3);
        assert_eq!(titles[0].volume_number, Some(2));
        assert_eq!(titles[1].volume_number, Some(10));
        assert_eq!(titles[2].volume_number, Some(37));
        assert_eq!(titles[2].file_format, FileFormat::Rar);
    }

    /// Patrón real de biblioteca: una subcarpeta por tomo dentro de la
    /// carpeta de la serie (ej. descargas donde cada volumen trae su
    /// propia carpeta). Sin el colapso de `series_grouping_folder`, esto
    /// agrupaba cada tomo como una serie nueva por su cuenta.
    #[test]
    fn groups_a_per_tomo_subfolder_layout_under_the_shared_series_folder() {
        let dir = tempfile::tempdir().unwrap();
        let series_dir = dir.path().join("Vagabond");
        write_file(
            &series_dir.join("Tomo 1").join("Tomo 1.pdf"),
            b"%PDF-1.4 fake",
        );
        write_file(
            &series_dir.join("Tomo 2").join("Tomo 2.pdf"),
            b"%PDF-1.4 fake",
        );

        let scanner = FsScanner;
        let result = scanner.scan(dir.path().to_str().unwrap()).unwrap();

        assert_eq!(
            result.len(),
            1,
            "debía agruparse en una única serie, no una por tomo"
        );
        assert_eq!(result[0].0.name, "Vagabond");
        assert_eq!(result[0].1.len(), 2);
    }

    /// Caso límite del fix anterior: una serie con un único tomo, también
    /// metido en su propia subcarpeta. Subir demasiado (hasta la raíz del
    /// escaneo) la mezclaría con todo lo demás de la biblioteca.
    #[test]
    fn keeps_a_single_tomo_series_named_after_its_own_folder_not_the_scan_root() {
        let dir = tempfile::tempdir().unwrap();
        let series_dir = dir.path().join("Oyasumi Punpun");
        write_file(
            &series_dir.join("Tomo 1").join("Tomo 1.pdf"),
            b"%PDF-1.4 fake",
        );

        let scanner = FsScanner;
        let result = scanner.scan(dir.path().to_str().unwrap()).unwrap();

        assert_eq!(result.len(), 1);
        assert_eq!(result[0].0.name, "Oyasumi Punpun");
    }

    #[test]
    fn detects_cbr_extension_that_is_actually_zip() {
        let dir = tempfile::tempdir().unwrap();
        let series_dir = dir.path().join("renombrado");
        write_file(&series_dir.join("tomo-1.cbr"), b"PK\x03\x04fake-zip-body");

        let scanner = FsScanner;
        let result = scanner.scan(dir.path().to_str().unwrap()).unwrap();

        assert_eq!(result[0].1[0].file_format, FileFormat::Zip);
    }

    #[test]
    fn ignores_unrecognized_files_even_with_candidate_extension() {
        let dir = tempfile::tempdir().unwrap();
        let series_dir = dir.path().join("basura");
        write_file(&series_dir.join("no-es-comic.pdf"), b"esto no es un pdf");

        let scanner = FsScanner;
        let result = scanner.scan(dir.path().to_str().unwrap()).unwrap();

        assert!(result.is_empty());
    }

    /// Validación manual contra una biblioteca real (no una de prueba
    /// generada). No se ejecuta en el test suite normal; se lanza a
    /// propósito con `LONGBOX_TEST_LIBRARY_PATH=<tu-carpeta> cargo test
    /// -- --ignored`.
    #[test]
    #[ignore]
    fn scans_real_user_library() {
        let path = std::env::var("LONGBOX_TEST_LIBRARY_PATH")
            .expect("define LONGBOX_TEST_LIBRARY_PATH con la ruta de tu biblioteca real");
        let scanner = FsScanner;
        let result = scanner.scan(&path).unwrap();

        for (series, titles) in &result {
            println!("== {} ({} títulos) ==", series.name, titles.len());
            for title in titles {
                println!(
                    "  [{:?}] vol={:?} {}",
                    title.file_format, title.volume_number, title.original_filename
                );
            }
        }

        assert!(!result.is_empty(), "no se encontró ninguna serie en {path}");
    }
}
