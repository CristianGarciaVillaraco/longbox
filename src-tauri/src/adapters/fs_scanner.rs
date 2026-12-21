use crate::domain::series::Series;
use crate::domain::title::Title;
use crate::ports::LibraryScanner;

pub struct FsScanner;

impl LibraryScanner for FsScanner {
    fn scan(&self, _root_path: &str) -> Result<Vec<(Series, Vec<Title>)>, String> {
        todo!("recorrer root_path, detectar PDF/CBR/CBZ por magic bytes y proponer agrupación")
    }
}
