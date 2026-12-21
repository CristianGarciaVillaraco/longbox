use crate::ports::ArchiveReader;

pub struct ComicArchiveReader;

impl ArchiveReader for ComicArchiveReader {
    fn list_pages(&self, _file_path: &str) -> Result<Vec<String>, String> {
        todo!("detectar RAR real vs ZIP renombrado por contenido y listar páginas")
    }
}
