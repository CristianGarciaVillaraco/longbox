use crate::domain::progress::Progress;
use crate::domain::series::Series;
use crate::domain::title::{FileFormat, ReadingDirection, Title};
use crate::ports::LibraryRepository;
use rusqlite::{params, Connection};
use std::path::PathBuf;

pub struct SqliteRepo {
    db_path: PathBuf,
}

impl SqliteRepo {
    pub fn new(db_path: PathBuf) -> Self {
        Self { db_path }
    }

    fn connect(&self) -> rusqlite::Result<Connection> {
        let conn = Connection::open(&self.db_path)?;
        conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS series (
                id TEXT PRIMARY KEY,
                name TEXT NOT NULL,
                display_order INTEGER NOT NULL
            );
            CREATE TABLE IF NOT EXISTS titles (
                id TEXT PRIMARY KEY,
                series_id TEXT NOT NULL REFERENCES series(id),
                file_path TEXT NOT NULL,
                file_format TEXT NOT NULL,
                original_filename TEXT NOT NULL,
                display_title TEXT NOT NULL,
                volume_number INTEGER,
                reading_direction TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS progress (
                title_id TEXT PRIMARY KEY REFERENCES titles(id),
                current_page INTEGER NOT NULL,
                total_pages INTEGER NOT NULL,
                updated_at TEXT NOT NULL
            );",
        )?;
        Ok(conn)
    }
}

fn format_to_str(format: &FileFormat) -> &'static str {
    match format {
        FileFormat::Pdf => "pdf",
        FileFormat::Rar => "rar",
        FileFormat::Zip => "zip",
    }
}

fn str_to_format(value: &str) -> FileFormat {
    match value {
        "pdf" => FileFormat::Pdf,
        "rar" => FileFormat::Rar,
        _ => FileFormat::Zip,
    }
}

fn direction_to_str(direction: &ReadingDirection) -> &'static str {
    match direction {
        ReadingDirection::LeftToRight => "ltr",
        ReadingDirection::RightToLeft => "rtl",
    }
}

fn str_to_direction(value: &str) -> ReadingDirection {
    match value {
        "rtl" => ReadingDirection::RightToLeft,
        _ => ReadingDirection::LeftToRight,
    }
}

impl LibraryRepository for SqliteRepo {
    fn save_series(&self, series: &Series, titles: &[Title]) -> Result<(), String> {
        let conn = self.connect().map_err(|e| e.to_string())?;

        conn.execute(
            "INSERT INTO series (id, name, display_order) VALUES (?1, ?2, ?3)
             ON CONFLICT(id) DO UPDATE SET name = excluded.name, display_order = excluded.display_order",
            params![series.id, series.name, series.display_order],
        )
        .map_err(|e| e.to_string())?;

        for title in titles {
            conn.execute(
                "INSERT INTO titles
                    (id, series_id, file_path, file_format, original_filename, display_title, volume_number, reading_direction)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
                 ON CONFLICT(id) DO UPDATE SET
                    series_id = excluded.series_id,
                    file_path = excluded.file_path,
                    file_format = excluded.file_format,
                    original_filename = excluded.original_filename,
                    display_title = excluded.display_title,
                    volume_number = excluded.volume_number,
                    reading_direction = excluded.reading_direction",
                params![
                    title.id,
                    title.series_id,
                    title.file_path,
                    format_to_str(&title.file_format),
                    title.original_filename,
                    title.display_title,
                    title.volume_number,
                    direction_to_str(&title.reading_direction),
                ],
            )
            .map_err(|e| e.to_string())?;
        }

        Ok(())
    }

    fn load_series(&self) -> Result<Vec<Series>, String> {
        let conn = self.connect().map_err(|e| e.to_string())?;
        let mut stmt = conn
            .prepare("SELECT id, name, display_order FROM series ORDER BY display_order")
            .map_err(|e| e.to_string())?;

        let rows = stmt
            .query_map([], |row| {
                Ok(Series {
                    id: row.get(0)?,
                    name: row.get(1)?,
                    display_order: row.get(2)?,
                })
            })
            .map_err(|e| e.to_string())?;

        rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
    }

    fn save_progress(&self, _progress: &Progress) -> Result<(), String> {
        todo!("se implementa junto con la pantalla de lectura")
    }

    fn load_progress(&self, _title_id: &str) -> Result<Option<Progress>, String> {
        todo!("se implementa junto con la pantalla de lectura")
    }
}

#[allow(dead_code)]
fn load_titles_for_series(conn: &Connection, series_id: &str) -> rusqlite::Result<Vec<Title>> {
    let mut stmt = conn.prepare(
        "SELECT id, series_id, file_path, file_format, original_filename, display_title, volume_number, reading_direction
         FROM titles WHERE series_id = ?1",
    )?;
    let rows = stmt.query_map(params![series_id], |row| {
        let format: String = row.get(3)?;
        let direction: String = row.get(7)?;
        Ok(Title {
            id: row.get(0)?,
            series_id: row.get(1)?,
            file_path: row.get(2)?,
            file_format: str_to_format(&format),
            original_filename: row.get(4)?,
            display_title: row.get(5)?,
            volume_number: row.get(6)?,
            reading_direction: str_to_direction(&direction),
        })
    })?;
    rows.collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saves_and_reloads_a_series_with_titles() {
        let dir = tempfile::tempdir().unwrap();
        let repo = SqliteRepo::new(dir.path().join("library.sqlite3"));

        let series = Series {
            id: "serie-1".into(),
            name: "bersek manga".into(),
            display_order: 0,
        };
        let titles = vec![Title {
            id: "titulo-1".into(),
            series_id: "serie-1".into(),
            file_path: "C:/comics/tomo1.pdf".into(),
            file_format: FileFormat::Pdf,
            original_filename: "tomo1.pdf".into(),
            display_title: "tomo1".into(),
            volume_number: Some(1),
            reading_direction: ReadingDirection::RightToLeft,
        }];

        repo.save_series(&series, &titles).unwrap();

        let loaded_series = repo.load_series().unwrap();
        assert_eq!(loaded_series.len(), 1);
        assert_eq!(loaded_series[0].name, "bersek manga");

        let conn = repo.connect().unwrap();
        let loaded_titles = load_titles_for_series(&conn, "serie-1").unwrap();
        assert_eq!(loaded_titles.len(), 1);
        assert_eq!(loaded_titles[0].volume_number, Some(1));
        assert_eq!(loaded_titles[0].reading_direction, ReadingDirection::RightToLeft);
    }
}
