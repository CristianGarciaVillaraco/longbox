use crate::domain::title::FileFormat;
use crate::ports::ArchiveReader;
use std::fs::File;
use std::io::Read;
use std::path::Path;

pub struct ComicArchiveReader;

const IMAGE_EXTENSIONS: [&str; 6] = ["jpg", "jpeg", "png", "gif", "webp", "bmp"];

fn is_image(name: &str) -> bool {
    Path::new(name)
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| IMAGE_EXTENSIONS.contains(&e.to_ascii_lowercase().as_str()))
        .unwrap_or(false)
}

/// Igual que en `fs_scanner`: el formato se decide por contenido, no por
/// la extensión del archivo (.cbr puede ser RAR real o ZIP renombrado).
fn sniff_format(path: &Path) -> Result<FileFormat, String> {
    let mut file = File::open(path).map_err(|e| e.to_string())?;
    let mut header = [0u8; 8];
    let read = file.read(&mut header).map_err(|e| e.to_string())?;
    let header = &header[..read];
    if header.starts_with(b"PK\x03\x04") || header.starts_with(b"PK\x05\x06") {
        Ok(FileFormat::Zip)
    } else if header.starts_with(b"Rar!\x1a\x07") {
        Ok(FileFormat::Rar)
    } else {
        Err(format!("{} no es un CBR/CBZ reconocible", path.display()))
    }
}

impl ArchiveReader for ComicArchiveReader {
    fn list_pages(&self, file_path: &str) -> Result<Vec<String>, String> {
        let path = Path::new(file_path);
        let mut pages: Vec<String> = match sniff_format(path)? {
            FileFormat::Zip => {
                let file = File::open(path).map_err(|e| e.to_string())?;
                let mut archive = zip::ZipArchive::new(file).map_err(|e| e.to_string())?;
                (0..archive.len())
                    .filter_map(|i| {
                        let entry = archive.by_index(i).ok()?;
                        entry.name().ok().map(|name| name.into_owned())
                    })
                    .filter(|name| is_image(name))
                    .collect()
            }
            FileFormat::Rar => {
                let file = File::open(path).map_err(|e| e.to_string())?;
                let archive = unrar_rs::RarArchive::open(file).map_err(|e| e.to_string())?;
                archive
                    .entries()
                    .filter(|entry| is_image(&entry.name))
                    .map(|entry| entry.name.clone())
                    .collect()
            }
            FileFormat::Pdf => {
                return Err("el PDF no pasa por ArchiveReader, se sirve directo al frontend".into());
            }
        };
        pages.sort();
        Ok(pages)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn lists_and_sorts_image_pages_in_a_cbz() {
        let dir = tempfile::tempdir().unwrap();
        let cbz_path = dir.path().join("tomo.cbz");

        let file = File::create(&cbz_path).unwrap();
        let mut writer = zip::ZipWriter::new(file);
        let options = zip::write::SimpleFileOptions::default();
        for name in ["page10.jpg", "page2.jpg", "notes.txt", "page1.jpg"] {
            writer.start_file(name, options).unwrap();
            writer.write_all(b"fake").unwrap();
        }
        writer.finish().unwrap();

        let reader = ComicArchiveReader;
        let pages = reader.list_pages(cbz_path.to_str().unwrap()).unwrap();

        assert_eq!(pages, vec!["page1.jpg", "page10.jpg", "page2.jpg"]);
    }

    /// Validación manual contra un CBR real de la biblioteca del usuario
    /// (RAR de verdad, confirmado por magic bytes). Se lanza a propósito
    /// con `cargo test -- --ignored`.
    #[test]
    #[ignore]
    fn lists_pages_of_a_real_cbr() {
        let path = r"C:\library\comics\bersek manga\Berserk - Tomo 37 (#325-333).cbr";
        let reader = ComicArchiveReader;
        let pages = reader.list_pages(path).unwrap();

        println!("{} páginas en {}", pages.len(), path);
        assert!(!pages.is_empty());
    }
}
