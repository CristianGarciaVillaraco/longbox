#[derive(Debug, Clone)]
pub struct Progress {
    pub title_id: String,
    pub current_page: u32,
    pub total_pages: u32,
    /// Solo se rellena al leer (el repositorio siempre estampa la hora
    /// real al guardar, este campo se ignora al escribir).
    pub updated_at: String,
}
