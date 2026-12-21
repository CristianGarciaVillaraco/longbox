#[derive(Debug, Clone)]
pub struct Series {
    pub id: String,
    pub name: String,
    pub display_order: i32,
    /// Ruta local absoluta o URL — el frontend decide cómo resolverla.
    pub cover: Option<String>,
}
