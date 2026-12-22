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

/// Páginas de imagen con su índice original en el archivo — hace falta el
/// índice porque la búsqueda por nombre de `unrar-rs` no siempre casa con
/// cómo WinRAR normaliza las rutas internas (separadores) de RAR reales.
fn collect_pages(path: &Path) -> Result<(FileFormat, Vec<(usize, String)>), String> {
    let format = sniff_format(path)?;
    let mut pages: Vec<(usize, String)> = match format {
        FileFormat::Zip => {
            let file = File::open(path).map_err(|e| e.to_string())?;
            let mut archive = zip::ZipArchive::new(file).map_err(|e| e.to_string())?;
            (0..archive.len())
                .filter_map(|i| {
                    let entry = archive.by_index(i).ok()?;
                    let name = entry.name().ok()?.into_owned();
                    Some((i, name))
                })
                .filter(|(_, name)| is_image(name))
                .collect()
        }
        FileFormat::Rar => {
            let file = File::open(path).map_err(|e| e.to_string())?;
            let archive = unrar_rs::RarArchive::open(file).map_err(|e| e.to_string())?;
            archive
                .entries()
                .enumerate()
                .filter(|(_, entry)| is_image(&entry.name))
                .map(|(i, entry)| (i, entry.name.clone()))
                .collect()
        }
        FileFormat::Pdf => {
            return Err("el PDF no pasa por ArchiveReader, se sirve directo al frontend".into());
        }
    };
    pages.sort_by(|a, b| a.1.cmp(&b.1));
    Ok((format, pages))
}

impl ArchiveReader for ComicArchiveReader {
    fn list_pages(&self, file_path: &str) -> Result<Vec<String>, String> {
        let (_, pages) = collect_pages(Path::new(file_path))?;
        Ok(pages.into_iter().map(|(_, name)| name).collect())
    }

    fn read_page(&self, file_path: &str, page_name: &str) -> Result<Vec<u8>, String> {
        let path = Path::new(file_path);
        let (format, pages) = collect_pages(path)?;
        let (index, _) = pages
            .into_iter()
            .find(|(_, name)| name == page_name)
            .ok_or_else(|| format!("página \"{page_name}\" no encontrada en {}", path.display()))?;

        match format {
            FileFormat::Zip => {
                let file = File::open(path).map_err(|e| e.to_string())?;
                let mut archive = zip::ZipArchive::new(file).map_err(|e| e.to_string())?;
                let mut entry = archive.by_index(index).map_err(|e| e.to_string())?;
                let mut bytes = Vec::new();
                entry.read_to_end(&mut bytes).map_err(|e| e.to_string())?;
                Ok(bytes)
            }
            FileFormat::Rar => {
                let file = File::open(path).map_err(|e| e.to_string())?;
                let mut archive = unrar_rs::RarArchive::open(file).map_err(|e| e.to_string())?;
                let mut bytes = Vec::new();
                archive
                    .by_index(index)
                    .map_err(|e| e.to_string())?
                    .copy_to(&mut bytes)
                    .map_err(|e| e.to_string())?;
                Ok(bytes)
            }
            FileFormat::Pdf => unreachable!("filtrado antes en collect_pages"),
        }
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

    #[test]
    fn reads_the_bytes_of_a_specific_page_in_a_cbz() {
        let dir = tempfile::tempdir().unwrap();
        let cbz_path = dir.path().join("tomo.cbz");

        let file = File::create(&cbz_path).unwrap();
        let mut writer = zip::ZipWriter::new(file);
        let options = zip::write::SimpleFileOptions::default();
        writer.start_file("page1.jpg", options).unwrap();
        writer.write_all(b"contenido-de-la-pagina-1").unwrap();
        writer.finish().unwrap();

        let reader = ComicArchiveReader;
        let bytes = reader
            .read_page(cbz_path.to_str().unwrap(), "page1.jpg")
            .unwrap();

        assert_eq!(bytes, b"contenido-de-la-pagina-1");
    }

    /// Validación manual contra un CBR real (RAR de verdad, confirmado
    /// por magic bytes). No se ejecuta en el test suite normal; se lanza
    /// a propósito con `LONGBOX_TEST_CBR_PATH=<tu-archivo.cbr> cargo
    /// test -- --ignored`.
    #[test]
    #[ignore]
    fn lists_and_reads_pages_of_a_real_cbr() {
        let path = std::env::var("LONGBOX_TEST_CBR_PATH")
            .expect("define LONGBOX_TEST_CBR_PATH con la ruta de un .cbr real");
        let reader = ComicArchiveReader;
        let pages = reader.list_pages(&path).unwrap();
        println!("{} páginas en {}", pages.len(), path);
        assert!(!pages.is_empty());

        let bytes = reader.read_page(&path, &pages[0]).unwrap();
        println!("primera página ({}): {} bytes", pages[0], bytes.len());
        assert!(!bytes.is_empty());
    }
}
