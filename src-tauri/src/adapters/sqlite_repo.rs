use crate::domain::progress::Progress;
use crate::domain::series::Series;
use crate::domain::title::Title;
use crate::ports::LibraryRepository;

pub struct SqliteRepo;

impl LibraryRepository for SqliteRepo {
    fn save_series(&self, _series: &Series, _titles: &[Title]) -> Result<(), String> {
        todo!("persistir en SQLite local")
    }

    fn load_series(&self) -> Result<Vec<Series>, String> {
        todo!("leer de SQLite local")
    }

    fn save_progress(&self, _progress: &Progress) -> Result<(), String> {
        todo!("persistir progreso en SQLite local")
    }

    fn load_progress(&self, _title_id: &str) -> Result<Option<Progress>, String> {
        todo!("leer progreso de SQLite local")
    }
}
