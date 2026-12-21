use crate::domain::progress::Progress;
use crate::domain::series::Series;
use crate::domain::title::Title;

/// Recorre una carpeta raíz y propone una agrupación en series — nunca
/// persiste nada por sí mismo, eso lo decide el usuario en la UI.
pub trait LibraryScanner {
    fn scan(&self, root_path: &str) -> Result<Vec<(Series, Vec<Title>)>, String>;
}

/// Abre un CBR/CBZ (detectado por contenido, no por extensión), lista sus
/// páginas y extrae los bytes de una página concreta.
pub trait ArchiveReader {
    fn list_pages(&self, file_path: &str) -> Result<Vec<String>, String>;
    fn read_page(&self, file_path: &str, page_name: &str) -> Result<Vec<u8>, String>;
}

pub trait LibraryRepository {
    fn save_series(&self, series: &Series, titles: &[Title]) -> Result<(), String>;
    fn load_series(&self) -> Result<Vec<Series>, String>;
    fn load_library(&self) -> Result<Vec<(Series, Vec<Title>)>, String>;
    fn load_title(&self, title_id: &str) -> Result<Option<Title>, String>;
    fn save_progress(&self, progress: &Progress) -> Result<(), String>;
    fn load_progress(&self, title_id: &str) -> Result<Option<Progress>, String>;
}
