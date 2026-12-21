// Comandos Tauri expuestos al frontend Angular. Cada uno delega en un
// puerto (ports::), nunca contiene lógica de negocio directamente.
use crate::adapters::fs_scanner::FsScanner;
use crate::adapters::sqlite_repo::SqliteRepo;
use crate::domain::series::Series;
use crate::domain::title::{FileFormat, ReadingDirection, Title};
use crate::ports::{LibraryRepository, LibraryScanner};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use tauri::{AppHandle, Manager};

#[derive(Serialize, Deserialize, Clone)]
pub struct TitleDto {
    pub id: String,
    pub series_id: String,
    pub file_path: String,
    pub file_format: String,
    pub original_filename: String,
    pub display_title: String,
    pub volume_number: Option<u32>,
    pub reading_direction: String,
}

impl From<&Title> for TitleDto {
    fn from(title: &Title) -> Self {
        TitleDto {
            id: title.id.clone(),
            series_id: title.series_id.clone(),
            file_path: title.file_path.clone(),
            file_format: match title.file_format {
                FileFormat::Pdf => "pdf",
                FileFormat::Rar => "rar",
                FileFormat::Zip => "zip",
            }
            .to_string(),
            original_filename: title.original_filename.clone(),
            display_title: title.display_title.clone(),
            volume_number: title.volume_number,
            reading_direction: match title.reading_direction {
                ReadingDirection::LeftToRight => "ltr",
                ReadingDirection::RightToLeft => "rtl",
            }
            .to_string(),
        }
    }
}

impl From<&TitleDto> for Title {
    fn from(dto: &TitleDto) -> Self {
        Title {
            id: dto.id.clone(),
            series_id: dto.series_id.clone(),
            file_path: dto.file_path.clone(),
            file_format: match dto.file_format.as_str() {
                "pdf" => FileFormat::Pdf,
                "rar" => FileFormat::Rar,
                _ => FileFormat::Zip,
            },
            original_filename: dto.original_filename.clone(),
            display_title: dto.display_title.clone(),
            volume_number: dto.volume_number,
            reading_direction: match dto.reading_direction.as_str() {
                "rtl" => ReadingDirection::RightToLeft,
                _ => ReadingDirection::LeftToRight,
            },
        }
    }
}

#[derive(Serialize, Deserialize, Clone)]
pub struct SeriesDto {
    pub id: String,
    pub name: String,
    pub display_order: i32,
    pub titles: Vec<TitleDto>,
}

fn db_path(app: &AppHandle) -> Result<PathBuf, String> {
    let dir = app.path().app_data_dir().map_err(|e| e.to_string())?;
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    Ok(dir.join("longbox.sqlite3"))
}

/// Escanea una carpeta raíz y propone una agrupación en series — no
/// persiste nada; eso solo ocurre si el usuario confirma con `save_library`.
#[tauri::command]
pub fn scan_library(root_path: String) -> Result<Vec<SeriesDto>, String> {
    let found = FsScanner.scan(&root_path)?;
    Ok(found
        .iter()
        .map(|(series, titles)| SeriesDto {
            id: series.id.clone(),
            name: series.name.clone(),
            display_order: series.display_order,
            titles: titles.iter().map(TitleDto::from).collect(),
        })
        .collect())
}

/// Persiste en SQLite local la organización ya confirmada/corregida por
/// el usuario.
#[tauri::command]
pub fn save_library(app: AppHandle, series_list: Vec<SeriesDto>) -> Result<(), String> {
    let repo = SqliteRepo::new(db_path(&app)?);
    for series_dto in &series_list {
        let series = Series {
            id: series_dto.id.clone(),
            name: series_dto.name.clone(),
            display_order: series_dto.display_order,
        };
        let titles: Vec<Title> = series_dto.titles.iter().map(Title::from).collect();
        repo.save_series(&series, &titles)?;
    }
    Ok(())
}
