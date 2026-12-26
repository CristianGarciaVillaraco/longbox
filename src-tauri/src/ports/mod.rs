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
    /// Añade ids a la lista de excluidos sin tocar `titles`/`progress` —
    /// a diferencia de `delete_title`, para cuando el id no existe todavía
    /// como fila de título (ej. al restaurar una copia de seguridad).
    fn mark_titles_excluded(&self, ids: &[String]) -> Result<(), String>;
    fn set_series_cover(&self, series_id: &str, cover: Option<String>) -> Result<(), String>;
    fn save_progress(&self, progress: &Progress) -> Result<(), String>;
    fn load_progress(&self, title_id: &str) -> Result<Option<Progress>, String>;

    /// Carpetas raíz configuradas donde el usuario guarda sus cómics/mangas.
    fn load_roots(&self) -> Result<Vec<String>, String>;
    fn add_root(&self, path: &str) -> Result<(), String>;
    fn remove_root(&self, path: &str) -> Result<(), String>;

    /// Escribe el plan ya calculado y ya validado por el llamador en una
    /// única transacción SQL. No calcula ninguna ruta, solo ejecuta los
    /// `UPDATE` con los valores exactos del plan (ver
    /// `adapters::root_remap::compute_root_remap_plan`).
    fn apply_root_remap(&self, plan: &RootRemapPlan) -> Result<(), String>;
}

/// Un tomo/serie que cuelga de la carpeta raíz que se está remapeando,
/// con su id/ruta ya recalculados bajo la carpeta nueva — nada de esto
/// toca disco, es puro cálculo sobre strings de ruta.
pub struct SeriesRemap {
    pub old_id: String,
    pub new_id: String,
    /// `Some` solo si `cover` era una ruta local anidada bajo la raíz
    /// vieja y hay que reescribirla; `None` = dejar `cover` tal cual (sin
    /// portada, URL remota, o ruta local fuera de la raíz).
    pub new_cover: Option<String>,
}

pub struct TitleRemap {
    pub old_id: String,
    pub new_id: String,
    pub new_series_id: String,
    pub new_file_path: String,
}

/// Plan completo de remapeo de una carpeta raíz: qué filas cambian y a
/// qué valores nuevos, antes de que nada se escriba en la base de datos.
pub struct RootRemapPlan {
    pub old_root: String,
    pub new_root: String,
    pub series: Vec<SeriesRemap>,
    pub titles: Vec<TitleRemap>,
    /// (id_viejo, id_nuevo) de `excluded_titles` — no siempre tienen fila
    /// en `titles` (p.ej. restaurados de una copia de seguridad), se
    /// tratan aparte.
    pub excluded_ids: Vec<(String, String)>,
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
