// Comandos Tauri expuestos al frontend Angular. Cada uno delega en un
// puerto (ports::), nunca contiene lógica de negocio directamente.
use crate::adapters::archive_reader::ComicArchiveReader;
use crate::adapters::fs_scanner::FsScanner;
use crate::adapters::import;
use crate::adapters::pdf_builder::ImagePdfBuilder;
use crate::adapters::root_remap;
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

#[tauri::command]
pub fn save_progress(app: AppHandle, progress: ProgressDto) -> Result<(), String> {
    let repo = SqliteRepo::new(db_path(&app)?);
    repo.save_progress(&Progress {
        title_id: progress.title_id,
        current_page: progress.current_page,
        total_pages: progress.total_pages,
        updated_at: String::new(),
    })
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

// --- Remapear la ruta de una carpeta raíz ---
// El id de cada serie/tomo ES su ruta absoluta en disco (ver
// `fs_scanner.rs`), así que mover/renombrar la carpeta de cómics rompería
// el progreso de lectura, la portada y demás personalizaciones si solo se
// cambia la carpeta configurada a mano. Esto reescribe en la base de
// datos todo lo que colgaba de la ruta vieja hacia la nueva, sin tocar
// ningún archivo real — valida todo (carpeta destino válida, sin chocar
// con otra raíz, cada archivo afectado ya presente en la ubicación nueva,
// ningún id nuevo coincide con contenido ya catalogado de otra raíz) antes
// de tocar la base de datos.

#[derive(Serialize)]
pub struct RootRemapSummaryDto {
    pub series: usize,
    pub titles: usize,
}

fn remap_root(
    repo: &dyn LibraryRepository,
    old_root: &str,
    new_root: &str,
) -> Result<RootRemapSummaryDto, String> {
    if old_root == new_root {
        return Err("La nueva ruta es igual a la actual".into());
    }
    if !Path::new(new_root).is_dir() {
        return Err(format!("{new_root} no es una carpeta válida"));
    }

    let roots = repo.load_roots()?;
    if !roots.iter().any(|r| r == old_root) {
        return Err(format!("{old_root} no es una carpeta raíz configurada"));
    }
    if roots.iter().any(|r| r == new_root) {
        return Err(format!("{new_root} ya es otra carpeta raíz configurada"));
    }

    let library = repo.load_library()?;
    let excluded = repo.load_excluded_titles()?;
    let plan = root_remap::compute_root_remap_plan(old_root, new_root, &library, &excluded);

    let missing = root_remap::missing_files(&plan);
    if !missing.is_empty() {
        return Err(format!(
            "Faltan {} archivo(s) en la nueva ubicación, por ejemplo: {}",
            missing.len(),
            missing
                .iter()
                .take(5)
                .cloned()
                .collect::<Vec<_>>()
                .join(", ")
        ));
    }

    let collisions = root_remap::colliding_ids(&plan, &library);
    if !collisions.is_empty() {
        return Err(format!(
            "La nueva ubicación choca con {} elemento(s) ya catalogados de otra carpeta raíz",
            collisions.len()
        ));
    }

    let summary = RootRemapSummaryDto {
        series: plan.series.len(),
        titles: plan.titles.len(),
    };
    repo.apply_root_remap(&plan)?;
    Ok(summary)
}

#[tauri::command]
pub fn remap_library_root(
    app: AppHandle,
    old_root: String,
    new_root: String,
) -> Result<RootRemapSummaryDto, String> {
    let repo = SqliteRepo::new(db_path(&app)?);
    remap_root(&repo, &old_root, &new_root)
}

// --- Copia de seguridad: exportar/importar toda la biblioteca a un JSON ---
// Pensado para no perder el progreso de lectura (series, tomos, qué se ha
// leído, carpetas raíz, títulos borrados a propósito) si hay que
// reinstalar o cambiar de disco — no es una forma de mover la biblioteca a
// otro equipo, porque `file_path` es una ruta absoluta: al restaurar, los
// cómics tienen que seguir estando en las mismas rutas para que algo
// aparezca. Formato propio y versionado (no un volcado crudo de SQLite) a
// propósito: así un cambio futuro en cómo organizamos/escaneamos las
// carpetas no rompe copias de seguridad antiguas sin posibilidad de
// migrarlas — el export queda desacoplado del esquema interno de SQLite.

const LIBRARY_EXPORT_FORMAT_VERSION: u32 = 1;

#[derive(Serialize, Deserialize)]
pub struct LibraryExportDto {
    pub format_version: u32,
    pub roots: Vec<String>,
    pub series: Vec<SeriesDto>,
    pub excluded_titles: Vec<String>,
}

#[derive(Serialize)]
pub struct ImportSummaryDto {
    pub series: usize,
    pub titles: usize,
    pub roots: usize,
}

fn build_library_export(repo: &dyn LibraryRepository) -> Result<LibraryExportDto, String> {
    Ok(LibraryExportDto {
        format_version: LIBRARY_EXPORT_FORMAT_VERSION,
        roots: repo.load_roots()?,
        series: library_to_series_dtos(repo.load_library()?),
        excluded_titles: repo.load_excluded_titles()?,
    })
}

fn apply_library_import(
    repo: &dyn LibraryRepository,
    export: &LibraryExportDto,
) -> Result<ImportSummaryDto, String> {
    if export.format_version != LIBRARY_EXPORT_FORMAT_VERSION {
        return Err(format!(
            "Formato de copia de seguridad no soportado (versión {}, se esperaba {LIBRARY_EXPORT_FORMAT_VERSION})",
            export.format_version
        ));
    }

    for root in &export.roots {
        repo.add_root(root)?;
    }

    let mut titles_count = 0;
    for (series, titles) in series_dtos_to_pairs(&export.series) {
        titles_count += titles.len();
        repo.save_series(&series, &titles)?;
    }
    for series_dto in &export.series {
        for title_dto in &series_dto.titles {
            if let Some(progress_dto) = &title_dto.progress {
                repo.save_progress(&Progress {
                    title_id: progress_dto.title_id.clone(),
                    current_page: progress_dto.current_page,
                    total_pages: progress_dto.total_pages,
                    updated_at: String::new(),
                })?;
            }
        }
    }
    repo.mark_titles_excluded(&export.excluded_titles)?;

    Ok(ImportSummaryDto {
        series: export.series.len(),
        titles: titles_count,
        roots: export.roots.len(),
    })
}

#[tauri::command]
pub fn export_library(app: AppHandle, path: String) -> Result<(), String> {
    let repo = SqliteRepo::new(db_path(&app)?);
    let export = build_library_export(&repo)?;
    let json = serde_json::to_string_pretty(&export).map_err(|e| e.to_string())?;
    fs::write(&path, json).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn import_library(app: AppHandle, path: String) -> Result<ImportSummaryDto, String> {
    let text = fs::read_to_string(&path).map_err(|e| e.to_string())?;
    let export: LibraryExportDto = serde_json::from_str(&text).map_err(|e| e.to_string())?;
    let repo = SqliteRepo::new(db_path(&app)?);
    apply_library_import(&repo, &export)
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

#[cfg(test)]
mod library_export_tests {
    use super::*;
    use crate::adapters::sqlite_repo::SqliteRepo;

    fn populated_repo() -> (tempfile::TempDir, SqliteRepo) {
        let dir = tempfile::tempdir().unwrap();
        let repo = SqliteRepo::new(dir.path().join("library.sqlite3"));

        repo.add_root("D:/comics").unwrap();

        let series = Series {
            id: "serie-1".to_string(),
            name: "Vagabond".to_string(),
            display_order: 0,
            cover: Some("D:/comics/Vagabond/cover.jpg".to_string()),
        };
        let title = Title {
            id: "tomo-1".to_string(),
            series_id: "serie-1".to_string(),
            file_path: "D:/comics/Vagabond/Tomo 1.pdf".to_string(),
            file_format: FileFormat::Pdf,
            original_filename: "Tomo 1.pdf".to_string(),
            display_title: "Tomo 1".to_string(),
            volume_number: Some(1),
            reading_direction: ReadingDirection::RightToLeft,
            position: 0,
        };
        repo.save_series(&series, std::slice::from_ref(&title))
            .unwrap();
        repo.save_progress(&Progress {
            title_id: "tomo-1".to_string(),
            current_page: 7,
            total_pages: 20,
            updated_at: String::new(),
        })
        .unwrap();
        // `delete_title` sobre un id que nunca existió como fila de título
        // simplemente lo marca excluido sin tocar nada más — es la forma
        // más simple de dejar un id en `excluded_titles` para este test.
        repo.delete_title("tomo-descartado").unwrap();

        (dir, repo)
    }

    #[test]
    fn export_then_import_restores_roots_series_progress_and_exclusions() {
        let (_source_dir, source_repo) = populated_repo();
        let export = build_library_export(&source_repo).unwrap();

        let target_dir = tempfile::tempdir().unwrap();
        let target_repo = SqliteRepo::new(target_dir.path().join("restored.sqlite3"));

        let summary = apply_library_import(&target_repo, &export).unwrap();
        assert_eq!(summary.roots, 1);
        assert_eq!(summary.series, 1);
        assert_eq!(summary.titles, 1);

        assert_eq!(
            target_repo.load_roots().unwrap(),
            vec!["D:/comics".to_string()]
        );

        let library = target_repo.load_library().unwrap();
        assert_eq!(library.len(), 1);
        let (series, titles) = &library[0];
        assert_eq!(series.name, "Vagabond");
        assert_eq!(titles.len(), 1);
        let (title, progress) = &titles[0];
        assert_eq!(title.display_title, "Tomo 1");
        let progress = progress.as_ref().expect("el progreso debía restaurarse");
        assert_eq!(progress.current_page, 7);

        assert_eq!(
            target_repo.load_excluded_titles().unwrap(),
            vec!["tomo-descartado".to_string()]
        );
    }

    #[test]
    fn import_rejects_an_unsupported_format_version() {
        let dir = tempfile::tempdir().unwrap();
        let repo = SqliteRepo::new(dir.path().join("library.sqlite3"));
        let export = LibraryExportDto {
            format_version: LIBRARY_EXPORT_FORMAT_VERSION + 1,
            roots: vec![],
            series: vec![],
            excluded_titles: vec![],
        };

        let result = apply_library_import(&repo, &export);

        assert!(result.is_err());
    }
}

#[cfg(test)]
mod root_remap_command_tests {
    use super::*;
    use crate::adapters::sqlite_repo::SqliteRepo;

    /// Crea `root/Vagabond/Tomo 1.pdf` (de verdad en disco) y devuelve los
    /// ids/rutas que usaría ese escaneo, listos para `save_series`.
    fn seed_vagabond_on_disk(root: &std::path::Path) -> (Series, Title) {
        let series_dir = root.join("Vagabond");
        fs::create_dir_all(&series_dir).unwrap();
        let file_path = series_dir.join("Tomo 1.pdf");
        fs::write(&file_path, b"%PDF-1.4 fake").unwrap();

        let series = Series {
            id: series_dir.to_string_lossy().to_string(),
            name: "Vagabond".to_string(),
            display_order: 0,
            cover: None,
        };
        let title = Title {
            id: file_path.to_string_lossy().to_string(),
            series_id: series.id.clone(),
            file_path: file_path.to_string_lossy().to_string(),
            file_format: FileFormat::Pdf,
            original_filename: "Tomo 1.pdf".to_string(),
            display_title: "Tomo 1".to_string(),
            volume_number: Some(1),
            reading_direction: ReadingDirection::LeftToRight,
            position: 0,
        };
        (series, title)
    }

    #[test]
    fn remap_library_root_restores_everything_when_the_new_folder_already_has_the_files() {
        let db_dir = tempfile::tempdir().unwrap();
        let repo = SqliteRepo::new(db_dir.path().join("library.sqlite3"));

        let old_root = tempfile::tempdir().unwrap();
        let (series, title) = seed_vagabond_on_disk(old_root.path());
        repo.add_root(&old_root.path().to_string_lossy()).unwrap();
        repo.save_series(&series, std::slice::from_ref(&title))
            .unwrap();
        repo.save_progress(&Progress {
            title_id: title.id.clone(),
            current_page: 5,
            total_pages: 20,
            updated_at: String::new(),
        })
        .unwrap();

        // El backend exige que el archivo ya exista en la ubicación
        // nueva — aquí simula que el usuario ya movió la carpeta de
        // verdad en disco antes de pedir el remapeo.
        let new_root = tempfile::tempdir().unwrap();
        seed_vagabond_on_disk(new_root.path());

        let summary = remap_root(
            &repo,
            &old_root.path().to_string_lossy(),
            &new_root.path().to_string_lossy(),
        )
        .unwrap();

        assert_eq!(summary.series, 1);
        assert_eq!(summary.titles, 1);
        assert_eq!(
            repo.load_roots().unwrap(),
            vec![new_root.path().to_string_lossy().to_string()]
        );

        let new_title_id = new_root
            .path()
            .join("Vagabond")
            .join("Tomo 1.pdf")
            .to_string_lossy()
            .to_string();
        let restored = repo.load_title(&new_title_id).unwrap().unwrap();
        assert_eq!(restored.display_title, "Tomo 1");
        assert!(repo.load_title(&title.id).unwrap().is_none());

        let progress = repo.load_progress(&new_title_id).unwrap().unwrap();
        assert_eq!(progress.current_page, 5);
    }

    #[test]
    fn remap_library_root_does_not_touch_a_sibling_root_or_its_titles() {
        let db_dir = tempfile::tempdir().unwrap();
        let repo = SqliteRepo::new(db_dir.path().join("library.sqlite3"));

        let moved_root = tempfile::tempdir().unwrap();
        let (moved_series, moved_title) = seed_vagabond_on_disk(moved_root.path());
        repo.add_root(&moved_root.path().to_string_lossy()).unwrap();
        repo.save_series(&moved_series, std::slice::from_ref(&moved_title))
            .unwrap();

        let untouched_root = tempfile::tempdir().unwrap();
        let (untouched_series, untouched_title) = seed_vagabond_on_disk(untouched_root.path());
        repo.add_root(&untouched_root.path().to_string_lossy())
            .unwrap();
        repo.save_series(&untouched_series, std::slice::from_ref(&untouched_title))
            .unwrap();

        let new_root = tempfile::tempdir().unwrap();
        seed_vagabond_on_disk(new_root.path());

        remap_root(
            &repo,
            &moved_root.path().to_string_lossy(),
            &new_root.path().to_string_lossy(),
        )
        .unwrap();

        assert!(
            repo.load_roots()
                .unwrap()
                .contains(&untouched_root.path().to_string_lossy().to_string())
        );
        let still_there = repo.load_title(&untouched_title.id).unwrap();
        assert_eq!(still_there.unwrap().id, untouched_title.id);
    }

    #[test]
    fn remap_library_root_aborts_with_zero_db_changes_when_a_file_is_missing_at_the_new_location() {
        let db_dir = tempfile::tempdir().unwrap();
        let repo = SqliteRepo::new(db_dir.path().join("library.sqlite3"));

        let old_root = tempfile::tempdir().unwrap();
        let (series, title) = seed_vagabond_on_disk(old_root.path());
        repo.add_root(&old_root.path().to_string_lossy()).unwrap();
        repo.save_series(&series, std::slice::from_ref(&title))
            .unwrap();

        // Carpeta destino real, pero SIN copiar el archivo dentro.
        let new_root = tempfile::tempdir().unwrap();

        let before_roots = repo.load_roots().unwrap();
        let before_title = repo.load_title(&title.id).unwrap();

        let result = remap_root(
            &repo,
            &old_root.path().to_string_lossy(),
            &new_root.path().to_string_lossy(),
        );

        assert!(result.is_err());
        assert_eq!(repo.load_roots().unwrap(), before_roots);
        assert_eq!(
            repo.load_title(&title.id).unwrap().map(|t| t.id),
            before_title.map(|t| t.id)
        );
    }

    #[test]
    fn remap_library_root_rejects_a_new_path_that_collides_with_another_configured_root() {
        let db_dir = tempfile::tempdir().unwrap();
        let repo = SqliteRepo::new(db_dir.path().join("library.sqlite3"));

        let old_root = tempfile::tempdir().unwrap();
        repo.add_root(&old_root.path().to_string_lossy()).unwrap();
        let other_root = tempfile::tempdir().unwrap();
        repo.add_root(&other_root.path().to_string_lossy()).unwrap();

        let result = remap_root(
            &repo,
            &old_root.path().to_string_lossy(),
            &other_root.path().to_string_lossy(),
        );

        assert!(result.is_err());
    }

    #[test]
    fn remap_library_root_rejects_a_new_path_that_is_not_a_directory() {
        let db_dir = tempfile::tempdir().unwrap();
        let repo = SqliteRepo::new(db_dir.path().join("library.sqlite3"));

        let old_root = tempfile::tempdir().unwrap();
        repo.add_root(&old_root.path().to_string_lossy()).unwrap();

        let result = remap_root(
            &repo,
            &old_root.path().to_string_lossy(),
            old_root.path().join("no-existe").to_string_lossy().as_ref(),
        );

        assert!(result.is_err());
    }
}
