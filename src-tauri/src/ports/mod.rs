use crate::domain::progress::Progress;
use crate::domain::series::Series;
use crate::domain::title::Title;

/// Una serie con sus títulos, cada uno con su progreso si lo tiene — lo
/// que carga la vista de catálogo de una sola vez.
pub type LibraryContents = Vec<(Series, Vec<(Title, Option<Progress>)>)>;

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
    /// Biblioteca completa con el progreso de cada título (join con
    /// `progress`) — es lo que necesita la vista de catálogo para pintar
    /// el porcentaje leído y decidir por dónde continuar.
    fn load_library(&self) -> Result<LibraryContents, String>;
    fn load_title(&self, title_id: &str) -> Result<Option<Title>, String>;
    /// Borra un título (y su progreso) de la biblioteca sin tocar el
    /// archivo en disco; si era el último de su serie, borra también la
    /// serie para que no quede un hueco vacío en el catálogo. El id queda
    /// recordado en `load_excluded_titles` para que un futuro escaneo no
    /// lo vuelva a traer.
    fn delete_title(&self, title_id: &str) -> Result<(), String>;
    /// Ids de títulos borrados explícitamente — un escaneo nunca debe
    /// volver a proponerlos, aunque el archivo siga en una carpeta raíz.
    fn load_excluded_titles(&self) -> Result<Vec<String>, String>;
    fn set_series_cover(&self, series_id: &str, cover: Option<String>) -> Result<(), String>;
    /// `allow_regress = false` nunca baja `current_page` por debajo de lo
    /// ya guardado (para el guardado automático al abrir un tomo, que
    /// puede caer en la página 1/última por un salto de límite entre
    /// tomos — no debe borrar progreso real ya alcanzado). `true` fija
    /// `current_page` al valor dado tal cual, incluso hacia atrás — para
    /// cuando el usuario pasa página de verdad dentro del lector, donde
    /// retroceder a propósito es una posición válida que sí debe quedar
    /// guardada como punto de retomada.
    fn save_progress(&self, progress: &Progress, allow_regress: bool) -> Result<(), String>;
    fn load_progress(&self, title_id: &str) -> Result<Option<Progress>, String>;

    /// Carpetas raíz configuradas donde el usuario guarda sus cómics/mangas.
    fn load_roots(&self) -> Result<Vec<String>, String>;
    fn add_root(&self, path: &str) -> Result<(), String>;
    fn remove_root(&self, path: &str) -> Result<(), String>;
}

/// Empaqueta una carpeta plana de imágenes sueltas (páginas escaneadas sin
/// agrupar aún) en uno o varios PDF, sin recomprimir — para bibliotecas que
/// llegan como imágenes individuales en vez de CBZ/CBR/PDF ya hechos.
pub trait PdfBuilder {
    /// Imágenes de la carpeta (no recursivo), en orden natural.
    fn list_images(&self, folder: &str) -> Result<Vec<String>, String>;
    /// Construye `{folder}/{group_name}.pdf` con esas imágenes, en el orden
    /// dado. Devuelve la ruta final del PDF generado.
    fn build_pdf(
        &self,
        folder: &str,
        group_name: &str,
        file_names: &[String],
    ) -> Result<String, String>;
}
