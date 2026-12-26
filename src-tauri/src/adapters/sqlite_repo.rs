use crate::domain::progress::Progress;
use crate::domain::series::Series;
use crate::domain::title::{FileFormat, ReadingDirection, Title};
use crate::ports::{LibraryContents, LibraryRepository, RootRemapPlan};
use rusqlite::{Connection, OptionalExtension, params};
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
                display_order INTEGER NOT NULL,
                cover TEXT
            );
            CREATE TABLE IF NOT EXISTS titles (
                id TEXT PRIMARY KEY,
                series_id TEXT NOT NULL REFERENCES series(id),
                file_path TEXT NOT NULL,
                file_format TEXT NOT NULL,
                original_filename TEXT NOT NULL,
                display_title TEXT NOT NULL,
                volume_number INTEGER,
                reading_direction TEXT NOT NULL,
                position INTEGER NOT NULL DEFAULT 0
            );
            CREATE TABLE IF NOT EXISTS progress (
                title_id TEXT PRIMARY KEY REFERENCES titles(id),
                current_page INTEGER NOT NULL,
                total_pages INTEGER NOT NULL,
                updated_at TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS library_roots (
                path TEXT PRIMARY KEY,
                display_order INTEGER NOT NULL
            );
            CREATE TABLE IF NOT EXISTS excluded_titles (
                id TEXT PRIMARY KEY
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

fn row_to_title(row: &rusqlite::Row) -> rusqlite::Result<Title> {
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
        position: row.get(8)?,
    })
}

const TITLE_COLUMNS: &str = "id, series_id, file_path, file_format, original_filename, display_title, volume_number, reading_direction, position";

fn row_to_progress(row: &rusqlite::Row, offset: usize) -> rusqlite::Result<Progress> {
    Ok(Progress {
        title_id: row.get(offset)?,
        current_page: row.get(offset + 1)?,
        total_pages: row.get(offset + 2)?,
        updated_at: row.get(offset + 3)?,
    })
}

fn load_titles_with_progress_for_series(
    conn: &Connection,
    series_id: &str,
) -> rusqlite::Result<Vec<(Title, Option<Progress>)>> {
    let sql = "SELECT t.id, t.series_id, t.file_path, t.file_format, t.original_filename,
                t.display_title, t.volume_number, t.reading_direction, t.position,
                p.title_id, p.current_page, p.total_pages, p.updated_at
         FROM titles t
         LEFT JOIN progress p ON p.title_id = t.id
         WHERE t.series_id = ?1
         ORDER BY t.position";
    let mut stmt = conn.prepare(sql)?;
    let rows = stmt.query_map(params![series_id], |row| {
        let title = row_to_title(row)?;
        let has_progress: Option<String> = row.get(9)?;
        let progress = has_progress
            .is_some()
            .then(|| row_to_progress(row, 9))
            .transpose()?;
        Ok((title, progress))
    })?;
    rows.collect()
}

impl LibraryRepository for SqliteRepo {
    fn save_series(&self, series: &Series, titles: &[Title]) -> Result<(), String> {
        let conn = self.connect().map_err(|e| e.to_string())?;

        // `cover` solo se pisa si llega un valor — si no, se conserva el
        // que ya hubiera. Antes el UPDATE ni siquiera tocaba `cover`, así
        // que cambiarla desde el detalle de la serie no se guardaba
        // nunca en una serie ya existente (bug real, encontrado probando
        // contra la biblioteca real). Con COALESCE en vez de un simple
        // `excluded.cover` se evita además que un reescaneo sin volver a
        // rellenar la portada la borre sin querer.
        conn.execute(
            "INSERT INTO series (id, name, display_order, cover) VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT(id) DO UPDATE SET
                name = excluded.name,
                display_order = excluded.display_order,
                cover = COALESCE(excluded.cover, series.cover)",
            params![series.id, series.name, series.display_order, series.cover],
        )
        .map_err(|e| e.to_string())?;

        for title in titles {
            conn.execute(
                "INSERT INTO titles
                    (id, series_id, file_path, file_format, original_filename, display_title, volume_number, reading_direction, position)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
                 ON CONFLICT(id) DO UPDATE SET
                    series_id = excluded.series_id,
                    file_path = excluded.file_path,
                    file_format = excluded.file_format,
                    original_filename = excluded.original_filename,
                    display_title = excluded.display_title,
                    volume_number = excluded.volume_number,
                    reading_direction = excluded.reading_direction,
                    position = excluded.position",
                params![
                    title.id,
                    title.series_id,
                    title.file_path,
                    format_to_str(&title.file_format),
                    title.original_filename,
                    title.display_title,
                    title.volume_number,
                    direction_to_str(&title.reading_direction),
                    title.position,
                ],
            )
            .map_err(|e| e.to_string())?;
        }

        Ok(())
    }

    fn load_series(&self) -> Result<Vec<Series>, String> {
        let conn = self.connect().map_err(|e| e.to_string())?;
        let mut stmt = conn
            .prepare("SELECT id, name, display_order, cover FROM series ORDER BY display_order")
            .map_err(|e| e.to_string())?;

        let rows = stmt
            .query_map([], |row| {
                Ok(Series {
                    id: row.get(0)?,
                    name: row.get(1)?,
                    display_order: row.get(2)?,
                    cover: row.get(3)?,
                })
            })
            .map_err(|e| e.to_string())?;

        rows.collect::<Result<Vec<_>, _>>()
            .map_err(|e| e.to_string())
    }

    fn load_library(&self) -> Result<LibraryContents, String> {
        let conn = self.connect().map_err(|e| e.to_string())?;
        let series_list = self.load_series()?;

        series_list
            .into_iter()
            .map(|series| {
                let titles = load_titles_with_progress_for_series(&conn, &series.id)
                    .map_err(|e| e.to_string())?;
                Ok((series, titles))
            })
            .collect()
    }

    fn load_title(&self, title_id: &str) -> Result<Option<Title>, String> {
        let conn = self.connect().map_err(|e| e.to_string())?;
        let sql = format!("SELECT {TITLE_COLUMNS} FROM titles WHERE id = ?1");
        conn.query_row(&sql, params![title_id], row_to_title)
            .optional()
            .map_err(|e| e.to_string())
    }

    fn delete_title(&self, title_id: &str) -> Result<(), String> {
        let conn = self.connect().map_err(|e| e.to_string())?;
        let series_id: Option<String> = conn
            .query_row(
                "SELECT series_id FROM titles WHERE id = ?1",
                params![title_id],
                |row| row.get(0),
            )
            .optional()
            .map_err(|e| e.to_string())?;

        conn.execute(
            "DELETE FROM progress WHERE title_id = ?1",
            params![title_id],
        )
        .map_err(|e| e.to_string())?;
        conn.execute("DELETE FROM titles WHERE id = ?1", params![title_id])
            .map_err(|e| e.to_string())?;
        // El archivo en disco no se toca — pero si sigue dentro de una
        // carpeta raíz configurada, un futuro escaneo lo encontraría de
        // nuevo. Se recuerda su id (= file_path) para que el escaneo lo
        // salte siempre a partir de ahora.
        conn.execute(
            "INSERT OR IGNORE INTO excluded_titles (id) VALUES (?1)",
            params![title_id],
        )
        .map_err(|e| e.to_string())?;

        if let Some(series_id) = series_id {
            let remaining: i64 = conn
                .query_row(
                    "SELECT COUNT(*) FROM titles WHERE series_id = ?1",
                    params![series_id],
                    |row| row.get(0),
                )
                .map_err(|e| e.to_string())?;
            if remaining == 0 {
                conn.execute("DELETE FROM series WHERE id = ?1", params![series_id])
                    .map_err(|e| e.to_string())?;
            }
        }
        Ok(())
    }

    fn set_series_cover(&self, series_id: &str, cover: Option<String>) -> Result<(), String> {
        let conn = self.connect().map_err(|e| e.to_string())?;
        conn.execute(
            "UPDATE series SET cover = ?2 WHERE id = ?1",
            params![series_id, cover],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    fn save_progress(&self, progress: &Progress) -> Result<(), String> {
        let conn = self.connect().map_err(|e| e.to_string())?;
        conn.execute(
            "INSERT INTO progress (title_id, current_page, total_pages, updated_at)
             VALUES (?1, ?2, ?3, datetime('now'))
             ON CONFLICT(title_id) DO UPDATE SET
                current_page = MAX(current_page, excluded.current_page),
                total_pages = excluded.total_pages,
                updated_at = excluded.updated_at",
            params![
                progress.title_id,
                progress.current_page,
                progress.total_pages
            ],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    fn load_progress(&self, title_id: &str) -> Result<Option<Progress>, String> {
        let conn = self.connect().map_err(|e| e.to_string())?;
        conn.query_row(
            "SELECT title_id, current_page, total_pages, updated_at FROM progress WHERE title_id = ?1",
            params![title_id],
            |row| row_to_progress(row, 0),
        )
        .optional()
        .map_err(|e| e.to_string())
    }

    fn load_roots(&self) -> Result<Vec<String>, String> {
        let conn = self.connect().map_err(|e| e.to_string())?;
        let mut stmt = conn
            .prepare("SELECT path FROM library_roots ORDER BY display_order")
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |row| row.get::<_, String>(0))
            .map_err(|e| e.to_string())?;
        rows.collect::<Result<Vec<_>, _>>()
            .map_err(|e| e.to_string())
    }

    fn add_root(&self, path: &str) -> Result<(), String> {
        let conn = self.connect().map_err(|e| e.to_string())?;
        let next_order: i32 = conn
            .query_row("SELECT COUNT(*) FROM library_roots", [], |row| row.get(0))
            .map_err(|e| e.to_string())?;
        conn.execute(
            "INSERT OR IGNORE INTO library_roots (path, display_order) VALUES (?1, ?2)",
            params![path, next_order],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    fn remove_root(&self, path: &str) -> Result<(), String> {
        let conn = self.connect().map_err(|e| e.to_string())?;
        conn.execute("DELETE FROM library_roots WHERE path = ?1", params![path])
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    fn load_excluded_titles(&self) -> Result<Vec<String>, String> {
        let conn = self.connect().map_err(|e| e.to_string())?;
        let mut stmt = conn
            .prepare("SELECT id FROM excluded_titles")
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |row| row.get::<_, String>(0))
            .map_err(|e| e.to_string())?;
        rows.collect::<Result<Vec<_>, _>>()
            .map_err(|e| e.to_string())
    }

    fn mark_titles_excluded(&self, ids: &[String]) -> Result<(), String> {
        let conn = self.connect().map_err(|e| e.to_string())?;
        for id in ids {
            conn.execute(
                "INSERT OR IGNORE INTO excluded_titles (id) VALUES (?1)",
                params![id],
            )
            .map_err(|e| e.to_string())?;
        }
        Ok(())
    }

    fn apply_root_remap(&self, plan: &RootRemapPlan) -> Result<(), String> {
        let mut conn = self.connect().map_err(|e| e.to_string())?;
        // `series`/`titles` tienen claves ajenas declaradas y SQLite las
        // aplica por defecto en este build — renombrar un id referenciado
        // violaría la restricción a mitad de la transacción (el padre con
        // el id viejo desaparece antes de que el hijo apunte al nuevo, o
        // al revés). Solo se puede cambiar antes de abrir la transacción,
        // y como esta conexión se descarta al salir de la función, no
        // hace falta volver a activarlo.
        conn.pragma_update(None, "foreign_keys", false)
            .map_err(|e| e.to_string())?;
        let tx = conn.transaction().map_err(|e| e.to_string())?;

        tx.execute(
            "UPDATE library_roots SET path = ?2 WHERE path = ?1",
            params![plan.old_root, plan.new_root],
        )
        .map_err(|e| e.to_string())?;

        for s in &plan.series {
            match &s.new_cover {
                Some(cover) => tx.execute(
                    "UPDATE series SET id = ?2, cover = ?3 WHERE id = ?1",
                    params![s.old_id, s.new_id, cover],
                ),
                None => tx.execute(
                    "UPDATE series SET id = ?2 WHERE id = ?1",
                    params![s.old_id, s.new_id],
                ),
            }
            .map_err(|e| e.to_string())?;
        }

        for t in &plan.titles {
            tx.execute(
                "UPDATE titles SET id = ?2, series_id = ?3, file_path = ?4 WHERE id = ?1",
                params![t.old_id, t.new_id, t.new_series_id, t.new_file_path],
            )
            .map_err(|e| e.to_string())?;
            tx.execute(
                "UPDATE progress SET title_id = ?2 WHERE title_id = ?1",
                params![t.old_id, t.new_id],
            )
            .map_err(|e| e.to_string())?;
        }

        for (old_id, new_id) in &plan.excluded_ids {
            tx.execute(
                "UPDATE excluded_titles SET id = ?2 WHERE id = ?1",
                params![old_id, new_id],
            )
            .map_err(|e| e.to_string())?;
        }

        tx.commit().map_err(|e| e.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_series_and_titles() -> (Series, Vec<Title>) {
        let series = Series {
            id: "serie-1".into(),
            name: "bersek manga".into(),
            display_order: 0,
            cover: None,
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
            position: 0,
        }];
        (series, titles)
    }

    #[test]
    fn saves_and_reloads_a_series_with_titles() {
        let dir = tempfile::tempdir().unwrap();
        let repo = SqliteRepo::new(dir.path().join("library.sqlite3"));
        let (series, titles) = sample_series_and_titles();

        repo.save_series(&series, &titles).unwrap();

        let loaded_series = repo.load_series().unwrap();
        assert_eq!(loaded_series.len(), 1);
        assert_eq!(loaded_series[0].name, "bersek manga");

        let library = repo.load_library().unwrap();
        assert_eq!(library.len(), 1);
        assert_eq!(library[0].1.len(), 1);
        assert_eq!(library[0].1[0].0.volume_number, Some(1));
        assert_eq!(
            library[0].1[0].0.reading_direction,
            ReadingDirection::RightToLeft
        );
        assert!(library[0].1[0].1.is_none());
    }

    /// Bug real encontrado probando contra la biblioteca real: el UPDATE
    /// del UPSERT de `save_series` no tocaba `cover`, así que cambiarla
    /// desde el detalle de una serie YA GUARDADA no se persistía nunca
    /// (solo funcionaba en el insert inicial, cuando la serie era nueva).
    #[test]
    fn updates_the_cover_of_an_already_saved_series() {
        let dir = tempfile::tempdir().unwrap();
        let repo = SqliteRepo::new(dir.path().join("library.sqlite3"));
        let (series, titles) = sample_series_and_titles();
        repo.save_series(&series, &titles).unwrap();

        let mut with_cover = series.clone();
        with_cover.cover = Some("https://example.com/cover.jpg".into());
        repo.save_series(&with_cover, &titles).unwrap();

        let loaded = repo.load_series().unwrap();
        assert_eq!(
            loaded[0].cover,
            Some("https://example.com/cover.jpg".into())
        );

        // Un reescaneo sin volver a rellenar la portada (cover: None) no
        // debería borrar la que ya había.
        let mut without_cover = series.clone();
        without_cover.cover = None;
        repo.save_series(&without_cover, &titles).unwrap();

        let loaded_again = repo.load_series().unwrap();
        assert_eq!(
            loaded_again[0].cover,
            Some("https://example.com/cover.jpg".into())
        );
    }

    #[test]
    fn loads_a_single_title_by_id() {
        let dir = tempfile::tempdir().unwrap();
        let repo = SqliteRepo::new(dir.path().join("library.sqlite3"));
        let (series, titles) = sample_series_and_titles();
        repo.save_series(&series, &titles).unwrap();

        let found = repo.load_title("titulo-1").unwrap();
        assert!(found.is_some());
        assert_eq!(found.unwrap().display_title, "tomo1");

        let missing = repo.load_title("no-existe").unwrap();
        assert!(missing.is_none());
    }

    #[test]
    fn saves_and_reloads_progress_and_shows_up_in_load_library() {
        let dir = tempfile::tempdir().unwrap();
        let repo = SqliteRepo::new(dir.path().join("library.sqlite3"));
        let (series, titles) = sample_series_and_titles();
        repo.save_series(&series, &titles).unwrap();

        assert!(repo.load_progress("titulo-1").unwrap().is_none());

        repo.save_progress(&Progress {
            title_id: "titulo-1".into(),
            current_page: 5,
            total_pages: 42,
            updated_at: String::new(),
        })
        .unwrap();

        let progress = repo.load_progress("titulo-1").unwrap().unwrap();
        assert_eq!(progress.current_page, 5);
        assert_eq!(progress.total_pages, 42);

        repo.save_progress(&Progress {
            title_id: "titulo-1".into(),
            current_page: 6,
            total_pages: 42,
            updated_at: String::new(),
        })
        .unwrap();
        assert_eq!(
            repo.load_progress("titulo-1")
                .unwrap()
                .unwrap()
                .current_page,
            6
        );

        let library = repo.load_library().unwrap();
        let (_, progress) = &library[0].1[0];
        assert_eq!(progress.as_ref().unwrap().current_page, 6);
    }

    #[test]
    fn saving_progress_never_regresses_the_current_page() {
        let dir = tempfile::tempdir().unwrap();
        let repo = SqliteRepo::new(dir.path().join("library.sqlite3"));
        let (series, titles) = sample_series_and_titles();
        repo.save_series(&series, &titles).unwrap();

        repo.save_progress(&Progress {
            title_id: "titulo-1".into(),
            current_page: 40,
            total_pages: 42,
            updated_at: String::new(),
        })
        .unwrap();

        // Volver a abrir el tomo (por ejemplo, un salto que siempre empieza
        // en la página 1) no debe borrar lo ya leído.
        repo.save_progress(&Progress {
            title_id: "titulo-1".into(),
            current_page: 1,
            total_pages: 42,
            updated_at: String::new(),
        })
        .unwrap();

        assert_eq!(
            repo.load_progress("titulo-1")
                .unwrap()
                .unwrap()
                .current_page,
            40
        );
    }

    #[test]
    fn sets_series_cover() {
        let dir = tempfile::tempdir().unwrap();
        let repo = SqliteRepo::new(dir.path().join("library.sqlite3"));
        let (series, titles) = sample_series_and_titles();
        repo.save_series(&series, &titles).unwrap();

        repo.set_series_cover("serie-1", Some("https://example.com/cover.jpg".into()))
            .unwrap();

        let loaded = repo.load_series().unwrap();
        assert_eq!(
            loaded[0].cover.as_deref(),
            Some("https://example.com/cover.jpg")
        );
    }

    #[test]
    fn manages_library_roots() {
        let dir = tempfile::tempdir().unwrap();
        let repo = SqliteRepo::new(dir.path().join("library.sqlite3"));

        assert!(repo.load_roots().unwrap().is_empty());

        repo.add_root(r"C:\library\comics").unwrap();
        repo.add_root(r"C:\library\manga").unwrap();
        assert_eq!(
            repo.load_roots().unwrap(),
            vec![
                r"C:\library\comics".to_string(),
                r"C:\library\manga".to_string()
            ]
        );

        repo.remove_root(r"C:\library\comics").unwrap();
        assert_eq!(
            repo.load_roots().unwrap(),
            vec![r"C:\library\manga".to_string()]
        );
    }

    #[test]
    fn apply_root_remap_rewrites_everything_in_one_transaction() {
        use crate::ports::{SeriesRemap, TitleRemap};

        let dir = tempfile::tempdir().unwrap();
        let repo = SqliteRepo::new(dir.path().join("library.sqlite3"));

        repo.add_root(r"D:\comics").unwrap();
        let (series, titles) = sample_series_and_titles();
        repo.save_series(&series, &titles).unwrap();
        repo.save_progress(&Progress {
            title_id: "titulo-1".into(),
            current_page: 3,
            total_pages: 10,
            updated_at: String::new(),
        })
        .unwrap();
        repo.mark_titles_excluded(&["titulo-descartado".to_string()])
            .unwrap();

        let plan = RootRemapPlan {
            old_root: r"D:\comics".to_string(),
            new_root: r"E:\biblioteca".to_string(),
            series: vec![SeriesRemap {
                old_id: "serie-1".to_string(),
                new_id: "serie-1-nueva".to_string(),
                new_cover: None,
            }],
            titles: vec![TitleRemap {
                old_id: "titulo-1".to_string(),
                new_id: "titulo-1-nuevo".to_string(),
                new_series_id: "serie-1-nueva".to_string(),
                new_file_path: r"E:\biblioteca\tomo1.pdf".to_string(),
            }],
            excluded_ids: vec![(
                "titulo-descartado".to_string(),
                "titulo-descartado-nuevo".to_string(),
            )],
        };

        repo.apply_root_remap(&plan).unwrap();

        assert_eq!(
            repo.load_roots().unwrap(),
            vec![r"E:\biblioteca".to_string()]
        );
        let loaded_series = repo.load_series().unwrap();
        assert_eq!(loaded_series.len(), 1);
        assert_eq!(loaded_series[0].id, "serie-1-nueva");

        let loaded_title = repo.load_title("titulo-1-nuevo").unwrap().unwrap();
        assert_eq!(loaded_title.series_id, "serie-1-nueva");
        assert_eq!(loaded_title.file_path, r"E:\biblioteca\tomo1.pdf");
        assert!(repo.load_title("titulo-1").unwrap().is_none());

        let progress = repo.load_progress("titulo-1-nuevo").unwrap().unwrap();
        assert_eq!(progress.current_page, 3);
        assert!(repo.load_progress("titulo-1").unwrap().is_none());

        assert_eq!(
            repo.load_excluded_titles().unwrap(),
            vec!["titulo-descartado-nuevo".to_string()]
        );
    }

    #[test]
    fn deletes_a_title_and_its_progress_but_keeps_the_series_with_the_remaining_one() {
        let dir = tempfile::tempdir().unwrap();
        let repo = SqliteRepo::new(dir.path().join("library.sqlite3"));
        let (series, mut titles) = sample_series_and_titles();
        titles.push(Title {
            id: "titulo-2".into(),
            series_id: "serie-1".into(),
            file_path: "C:/comics/tomo2.pdf".into(),
            file_format: FileFormat::Pdf,
            original_filename: "tomo2.pdf".into(),
            display_title: "tomo2".into(),
            volume_number: Some(2),
            reading_direction: ReadingDirection::RightToLeft,
            position: 1,
        });
        repo.save_series(&series, &titles).unwrap();
        repo.save_progress(&Progress {
            title_id: "titulo-1".into(),
            current_page: 3,
            total_pages: 10,
            updated_at: String::new(),
        })
        .unwrap();

        repo.delete_title("titulo-1").unwrap();

        assert!(repo.load_title("titulo-1").unwrap().is_none());
        assert!(repo.load_progress("titulo-1").unwrap().is_none());
        assert!(repo.load_title("titulo-2").unwrap().is_some());
        assert_eq!(repo.load_series().unwrap().len(), 1);
        assert_eq!(
            repo.load_excluded_titles().unwrap(),
            vec!["titulo-1".to_string()]
        );
    }

    #[test]
    fn deletes_the_series_too_when_its_last_title_is_deleted() {
        let dir = tempfile::tempdir().unwrap();
        let repo = SqliteRepo::new(dir.path().join("library.sqlite3"));
        let (series, titles) = sample_series_and_titles();
        repo.save_series(&series, &titles).unwrap();

        repo.delete_title("titulo-1").unwrap();

        assert!(repo.load_title("titulo-1").unwrap().is_none());
        assert!(
            repo.load_series().unwrap().is_empty(),
            "la serie sin tomos no debía quedar huérfana en el catálogo"
        );
    }
}
