// Comandos Tauri expuestos al frontend Angular. Cada uno delega en un
// puerto (ports::), nunca contiene lógica de negocio directamente.
use crate::adapters::archive_reader::ComicArchiveReader;
use crate::adapters::fs_scanner::FsScanner;
use crate::adapters::import;
use crate::adapters::pdf_builder::ImagePdfBuilder;
use crate::adapters::sqlite_repo::SqliteRepo;
use crate::domain::progress::Progress;
use crate::domain::series::Series;
use crate::domain::title::{FileFormat, ReadingDirection, Title};
use crate::ports::{ArchiveReader, LibraryContents, LibraryRepository, LibraryScanner, PdfBuilder};
use base64::{Engine, engine::general_purpose::STANDARD};
use rusqlite::OptionalExtension;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use tauri::{AppHandle, Manager};

#[derive(Serialize, Deserialize, Clone)]
pub struct ProgressDto {
    pub title_id: String,
    pub current_page: u32,
    pub total_pages: u32,
    #[serde(skip_serializing_if = "String::is_empty", default)]
    pub updated_at: String,
}

impl From<&Progress> for ProgressDto {
    fn from(p: &Progress) -> Self {
        ProgressDto {
            title_id: p.title_id.clone(),
            current_page: p.current_page,
            total_pages: p.total_pages,
            updated_at: p.updated_at.clone(),
        }
    }
}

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
    pub position: u32,
    /// Solo viene rellenado cuando el título llega a través de
    /// `load_library` (join con la tabla de progreso).
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub progress: Option<ProgressDto>,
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
            position: title.position,
            progress: None,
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
            position: dto.position,
        }
    }
}

#[derive(Serialize, Deserialize, Clone)]
pub struct SeriesDto {
    pub id: String,
    pub name: String,
    pub display_order: i32,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub cover: Option<String>,
    pub titles: Vec<TitleDto>,
}

/// El harness e2e fija `LONGBOX_DB_PATH` para que los tests nunca toquen
/// la SQLite real de desarrollo (antes se mezclaban y había que limpiar
/// datos de prueba a mano cada dos por tres).
fn db_path(app: &AppHandle) -> Result<PathBuf, String> {
    if let Ok(override_path) = std::env::var("LONGBOX_DB_PATH") {
        let path = PathBuf::from(override_path);
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        }
        return Ok(path);
    }
    let dir = app.path().app_data_dir().map_err(|e| e.to_string())?;
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    Ok(dir.join("longbox.sqlite3"))
}

fn series_dtos_to_pairs(series_list: &[SeriesDto]) -> Vec<(Series, Vec<Title>)> {
    series_list
        .iter()
        .map(|dto| {
            let series = Series {
                id: dto.id.clone(),
                name: dto.name.clone(),
                display_order: dto.display_order,
                cover: dto.cover.clone(),
            };
            let titles: Vec<Title> = dto.titles.iter().map(Title::from).collect();
            (series, titles)
        })
        .collect()
}

fn pairs_to_series_dtos(pairs: Vec<(Series, Vec<Title>)>) -> Vec<SeriesDto> {
    pairs
        .into_iter()
        .map(|(series, titles)| SeriesDto {
            id: series.id,
            name: series.name,
            display_order: series.display_order,
            cover: series.cover,
            titles: titles.iter().map(TitleDto::from).collect(),
        })
        .collect()
}

fn library_to_series_dtos(pairs: LibraryContents) -> Vec<SeriesDto> {
    pairs
        .into_iter()
        .map(|(series, titles)| SeriesDto {
            id: series.id,
            name: series.name,
            display_order: series.display_order,
            cover: series.cover,
            titles: titles
                .iter()
                .map(|(title, progress)| {
                    let mut dto = TitleDto::from(title);
                    dto.progress = progress.as_ref().map(ProgressDto::from);
                    dto
                })
                .collect(),
        })
        .collect()
}

/// Quita del resultado del escaneo cualquier título borrado explícitamente
/// antes (ver `delete_title`) — sin esto, un escaneo de una carpeta que
/// todavía contiene el archivo lo volvería a proponer.
fn filter_excluded(
    found: Vec<(Series, Vec<Title>)>,
    excluded: &std::collections::HashSet<String>,
) -> Vec<(Series, Vec<Title>)> {
    found
        .into_iter()
        .map(|(series, titles)| {
            let titles: Vec<Title> = titles
                .into_iter()
                .filter(|t| !excluded.contains(&t.id))
                .collect();
            (series, titles)
        })
        .filter(|(_, titles)| !titles.is_empty())
        .collect()
}

/// Escanea una carpeta raíz y propone una agrupación en series — no
/// persiste nada; eso solo ocurre si el usuario confirma con `save_library`.
#[tauri::command]
pub fn scan_library(app: AppHandle, root_path: String) -> Result<Vec<SeriesDto>, String> {
    let found = FsScanner.scan(&root_path)?;
    let repo = SqliteRepo::new(db_path(&app)?);
    let excluded: std::collections::HashSet<String> =
        repo.load_excluded_titles()?.into_iter().collect();
    Ok(pairs_to_series_dtos(filter_excluded(found, &excluded)))
}

/// Persiste en SQLite local la organización ya confirmada/corregida por
/// el usuario.
#[tauri::command]
pub fn save_library(app: AppHandle, series_list: Vec<SeriesDto>) -> Result<(), String> {
    let repo = SqliteRepo::new(db_path(&app)?);
    for (series, titles) in series_dtos_to_pairs(&series_list) {
        repo.save_series(&series, &titles)?;
    }
    Ok(())
}

/// Carga la biblioteca ya guardada, con el progreso de cada título
/// incluido (para la vista de catálogo).
#[tauri::command]
pub fn load_library(app: AppHandle) -> Result<Vec<SeriesDto>, String> {
    let repo = SqliteRepo::new(db_path(&app)?);
    Ok(library_to_series_dtos(repo.load_library()?))
}

/// Un único título por id (para abrir el lector directamente).
#[tauri::command]
pub fn get_title(app: AppHandle, title_id: String) -> Result<Option<TitleDto>, String> {
    let repo = SqliteRepo::new(db_path(&app)?);
    Ok(repo.load_title(&title_id)?.as_ref().map(TitleDto::from))
}

/// Quita un tomo de la biblioteca (fila + progreso, y la serie si queda
/// vacía) sin tocar su archivo en disco. Queda recordado como excluido
/// (ver `filter_excluded`) para que un futuro escaneo de esa carpeta no lo
/// vuelva a proponer.
#[tauri::command]
pub fn delete_title(app: AppHandle, title_id: String) -> Result<(), String> {
    let repo = SqliteRepo::new(db_path(&app)?);
    repo.delete_title(&title_id)
}

#[tauri::command]
pub fn set_series_cover(
    app: AppHandle,
    series_id: String,
    cover: Option<String>,
) -> Result<(), String> {
    let repo = SqliteRepo::new(db_path(&app)?);
    repo.set_series_cover(&series_id, cover)
}

/// Lista los nombres de página de un CBR/CBZ (no aplica a PDF).
#[tauri::command]
pub fn list_pages(file_path: String) -> Result<Vec<String>, String> {
    ComicArchiveReader.list_pages(&file_path)
}

/// Bytes de una página de CBR/CBZ, codificados en base64 para cruzar el
/// puente de Tauri sin reventar el tamaño del JSON de golpe.
#[tauri::command]
pub fn read_page(file_path: String, page_name: String) -> Result<String, String> {
    let bytes = ComicArchiveReader.read_page(&file_path, &page_name)?;
    Ok(STANDARD.encode(bytes))
}

/// `allow_regress`: ver doc de `LibraryRepository::save_progress` — el
/// lector pasa `true` al pasar página de verdad (retroceder a propósito
/// debe quedar guardado), y `false` solo al dejar constancia de "este es
/// el tomo/página actual" nada más abrir, para no perder progreso real
/// por un salto que entra por un límite (primera o última página).
#[tauri::command]
pub fn save_progress(
    app: AppHandle,
    progress: ProgressDto,
    allow_regress: bool,
) -> Result<(), String> {
    let repo = SqliteRepo::new(db_path(&app)?);
    repo.save_progress(
        &Progress {
            title_id: progress.title_id,
            current_page: progress.current_page,
            total_pages: progress.total_pages,
            updated_at: String::new(),
        },
        allow_regress,
    )
}

#[tauri::command]
pub fn load_progress(app: AppHandle, title_id: String) -> Result<Option<ProgressDto>, String> {
    let repo = SqliteRepo::new(db_path(&app)?);
    Ok(repo
        .load_progress(&title_id)?
        .map(|p| ProgressDto::from(&p)))
}

/// Carpetas raíz configuradas donde viven los cómics/mangas del usuario.
#[tauri::command]
pub fn load_roots(app: AppHandle) -> Result<Vec<String>, String> {
    let repo = SqliteRepo::new(db_path(&app)?);
    repo.load_roots()
}

#[tauri::command]
pub fn add_root(app: AppHandle, path: String) -> Result<(), String> {
    let repo = SqliteRepo::new(db_path(&app)?);
    repo.add_root(&path)
}

#[tauri::command]
pub fn remove_root(app: AppHandle, path: String) -> Result<(), String> {
    let repo = SqliteRepo::new(db_path(&app)?);
    repo.remove_root(&path)
}

// --- Ajustes clave/valor y capturas de página ---
// Deliberadamente sin puerto/adaptador propio (a diferencia del resto de
// comandos): son dos operaciones pequeñas y planas, montar toda la
// maquinaria hexagonal para esto no compensaba dado el alcance de esta
// tanda de cambios.

fn ensure_settings_table(conn: &rusqlite::Connection) -> rusqlite::Result<()> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS app_settings (key TEXT PRIMARY KEY, value TEXT NOT NULL);",
    )
}

#[tauri::command]
pub fn get_setting(app: AppHandle, key: String) -> Result<Option<String>, String> {
    let conn = rusqlite::Connection::open(db_path(&app)?).map_err(|e| e.to_string())?;
    ensure_settings_table(&conn).map_err(|e| e.to_string())?;
    conn.query_row(
        "SELECT value FROM app_settings WHERE key = ?1",
        rusqlite::params![key],
        |row| row.get(0),
    )
    .optional()
    .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn set_setting(app: AppHandle, key: String, value: String) -> Result<(), String> {
    let conn = rusqlite::Connection::open(db_path(&app)?).map_err(|e| e.to_string())?;
    ensure_settings_table(&conn).map_err(|e| e.to_string())?;
    conn.execute(
        "INSERT INTO app_settings (key, value) VALUES (?1, ?2)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        rusqlite::params![key, value],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

fn sanitize_path_segment(name: &str) -> String {
    name.chars()
        .map(|c| if r#"/\:*?"<>|"#.contains(c) { '_' } else { c })
        .collect()
}

/// Guarda una página capturada como imagen en
/// `{carpeta}/{nombre de la serie}/{nombre de archivo}`. Devuelve la ruta
/// final para que el frontend pueda confirmarla al usuario.
#[tauri::command]
pub fn save_screenshot(
    folder: String,
    series_name: String,
    file_name: String,
    data_base64: String,
) -> Result<String, String> {
    let bytes = STANDARD.decode(&data_base64).map_err(|e| e.to_string())?;
    let dir = std::path::Path::new(&folder).join(sanitize_path_segment(&series_name));
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let path = dir.join(sanitize_path_segment(&file_name));
    fs::write(&path, bytes).map_err(|e| e.to_string())?;
    Ok(path.to_string_lossy().to_string())
}

// --- Caché de portadas redimensionadas ---
// El downscaling por defecto del navegador al mostrar una portada de
// ~1000px en una tarjeta de ~170px se ve notablemente más suave que
// reducirla antes con un filtro de calidad (Lanczos3) y dejar que el
// navegador haga solo el último ajuste fino. Sin dependencia HTTP nueva:
// para portadas por URL, el frontend ya descarga los bytes (tiene
// `fetch`); aquí solo se decodifica, redimensiona y cachea en disco.

const COVER_CACHE_MAX_DIM: u32 = 480;

fn cover_cache_dir(app: &AppHandle) -> Result<PathBuf, String> {
    let dir = app
        .path()
        .app_data_dir()
        .map_err(|e| e.to_string())?
        .join("cover_cache");
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    Ok(dir)
}

/// Clave de caché estable a partir de la URL o ruta original — si la
/// portada cambia, cambia la clave y se genera una entrada nueva; la
/// antigua queda huérfana (sin recolector de basura: alcance de un
/// cambio tan pequeño no lo justifica).
fn cache_key(source: &str) -> String {
    use std::collections::hash_map::DefaultHasher;
    use std::hash::{Hash, Hasher};
    let mut hasher = DefaultHasher::new();
    source.hash(&mut hasher);
    format!("{:016x}", hasher.finish())
}

fn resize_and_write(bytes: &[u8], cache_path: &PathBuf) -> Result<(), String> {
    let img = image::load_from_memory(bytes).map_err(|e| e.to_string())?;
    let longest = img.width().max(img.height());
    let resized = if longest > COVER_CACHE_MAX_DIM {
        let scale = COVER_CACHE_MAX_DIM as f32 / longest as f32;
        img.resize(
            (img.width() as f32 * scale) as u32,
            (img.height() as f32 * scale) as u32,
            image::imageops::FilterType::Lanczos3,
        )
    } else {
        img
    };
    let mut out = fs::File::create(cache_path).map_err(|e| e.to_string())?;
    resized
        .write_to(&mut out, image::ImageOutputFormat::Jpeg(85))
        .map_err(|e| e.to_string())
}

/// Portada ya en disco (archivo local elegido por el usuario).
#[tauri::command]
pub fn cache_cover_from_path(app: AppHandle, source_path: String) -> Result<String, String> {
    let cache_path = cover_cache_dir(&app)?.join(format!("{}.jpg", cache_key(&source_path)));
    if !cache_path.exists() {
        let bytes = fs::read(&source_path).map_err(|e| e.to_string())?;
        resize_and_write(&bytes, &cache_path)?;
    }
    Ok(cache_path.to_string_lossy().to_string())
}

/// Portada por URL: el frontend ya descargó los bytes (base64) vía
/// `fetch`, aquí solo se redimensiona y cachea.
#[tauri::command]
pub fn cache_cover_from_bytes(
    app: AppHandle,
    source_key: String,
    data_base64: String,
) -> Result<String, String> {
    let cache_path = cover_cache_dir(&app)?.join(format!("{}.jpg", cache_key(&source_key)));
    if !cache_path.exists() {
        let bytes = STANDARD.decode(&data_base64).map_err(|e| e.to_string())?;
        resize_and_write(&bytes, &cache_path)?;
    }
    Ok(cache_path.to_string_lossy().to_string())
}

// --- Creación de PDF a partir de una carpeta de imágenes sueltas ---

#[derive(Serialize, Deserialize, Clone)]
pub struct PdfGroupDto {
    pub name: String,
    pub files: Vec<String>,
}

/// Imágenes sueltas (no recursivo) de una carpeta, en orden natural —
/// punto de partida para que el usuario las agrupe en tomos en la UI.
#[tauri::command]
pub fn scan_image_folder(folder: String) -> Result<Vec<String>, String> {
    ImagePdfBuilder.list_images(&folder)
}

/// Construye un PDF por grupo (tomo) en la misma carpeta de origen. Si
/// `add_to_library` es true, además escanea esa carpeta y la guarda, para
/// que los PDF recién creados aparezcan ya en la biblioteca. Si
/// `delete_source_images` es true, borra las imágenes originales de cada
/// grupo una vez construido su PDF (lo usa el import por arrastrar y
/// soltar, para no dejar las fotos sueltas duplicadas junto al PDF; la
/// herramienta "Crear PDF desde imágenes" las deja tal cual, por si el
/// usuario quiere revisarlas después).
#[tauri::command]
pub fn build_pdfs_from_images(
    app: AppHandle,
    folder: String,
    groups: Vec<PdfGroupDto>,
    add_to_library: bool,
    delete_source_images: bool,
) -> Result<Vec<String>, String> {
    let mut paths = Vec::with_capacity(groups.len());
    for group in &groups {
        let path = ImagePdfBuilder.build_pdf(&folder, &group.name, &group.files)?;
        paths.push(path);
        if delete_source_images {
            for file in &group.files {
                fs::remove_file(Path::new(&folder).join(file)).map_err(|e| e.to_string())?;
            }
        }
    }

    if add_to_library {
        let found = FsScanner.scan(&folder)?;
        let repo = SqliteRepo::new(db_path(&app)?);
        for (series, titles) in found {
            repo.save_series(&series, &titles)?;
        }
    }

    Ok(paths)
}

// --- Importar por arrastrar y soltar (carpeta/zip, posiblemente anidado) ---

#[derive(Serialize)]
pub struct ImportResultDto {
    pub destination_root: String,
    pub pending_image_groups: Vec<String>,
}

/// Extrae zips/rar anidados sin límite, limpia sobrantes, y mueve el
/// resultado a `destination_root` (para escanearla con `scan_library`,
/// igual que cualquier otra carpeta raíz). Si se pidió empaquetar
/// imágenes en PDF, `pending_image_groups` trae las carpetas de fotos
/// sueltas encontradas — el frontend las enseña para revisar/reordenar
/// antes de construir cada PDF con `build_pdfs_from_images`.
#[tauri::command]
pub fn import_dropped_paths(
    dropped_paths: Vec<String>,
    destination_root: String,
    pack_images_as_pdf: bool,
) -> Result<ImportResultDto, String> {
    let result =
        import::import_dropped_paths(&dropped_paths, &destination_root, pack_images_as_pdf)?;
    Ok(ImportResultDto {
        destination_root: result.destination_root,
        pending_image_groups: result.pending_image_groups,
    })
}

#[cfg(test)]
mod cover_cache_tests {
    use super::*;

    fn write_fake_image(path: &std::path::Path, width: u32, height: u32) {
        let img = image::RgbImage::from_pixel(width, height, image::Rgb([200, 120, 60]));
        img.save(path).unwrap();
    }

    #[test]
    fn resizes_a_large_cover_down_to_the_cache_limit() {
        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("source.png");
        write_fake_image(&source, 1000, 1400);
        let bytes = fs::read(&source).unwrap();

        let cache_path = dir.path().join("cached.jpg");
        resize_and_write(&bytes, &cache_path).unwrap();

        let cached = image::open(&cache_path).unwrap();
        assert!(cached.width() <= COVER_CACHE_MAX_DIM);
        assert!(cached.height() <= COVER_CACHE_MAX_DIM);
    }

    #[test]
    fn leaves_a_small_cover_at_its_original_size() {
        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("source.png");
        write_fake_image(&source, 100, 140);
        let bytes = fs::read(&source).unwrap();

        let cache_path = dir.path().join("cached.jpg");
        resize_and_write(&bytes, &cache_path).unwrap();

        let cached = image::open(&cache_path).unwrap();
        assert_eq!(cached.width(), 100);
        assert_eq!(cached.height(), 140);
    }
}

#[cfg(test)]
mod filter_excluded_tests {
    use super::*;

    fn sample_title(id: &str) -> Title {
        Title {
            id: id.to_string(),
            series_id: "serie-1".to_string(),
            file_path: id.to_string(),
            file_format: FileFormat::Pdf,
            original_filename: "tomo.pdf".to_string(),
            display_title: "tomo".to_string(),
            volume_number: None,
            reading_direction: ReadingDirection::LeftToRight,
            position: 0,
        }
    }

    #[test]
    fn drops_only_the_excluded_titles() {
        let series = Series {
            id: "serie-1".to_string(),
            name: "serie".to_string(),
            display_order: 0,
            cover: None,
        };
        let found = vec![(
            series,
            vec![sample_title("tomo1.pdf"), sample_title("tomo2.pdf")],
        )];
        let excluded = std::collections::HashSet::from(["tomo1.pdf".to_string()]);

        let result = filter_excluded(found, &excluded);

        assert_eq!(result.len(), 1);
        assert_eq!(result[0].1.len(), 1);
        assert_eq!(result[0].1[0].id, "tomo2.pdf");
    }

    #[test]
    fn drops_the_whole_series_when_all_its_titles_are_excluded() {
        let series = Series {
            id: "serie-1".to_string(),
            name: "serie".to_string(),
            display_order: 0,
            cover: None,
        };
        let found = vec![(series, vec![sample_title("tomo1.pdf")])];
        let excluded = std::collections::HashSet::from(["tomo1.pdf".to_string()]);

        let result = filter_excluded(found, &excluded);

        assert!(result.is_empty());
    }
}
