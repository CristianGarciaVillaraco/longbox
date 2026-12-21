#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileFormat {
    Pdf,
    Rar,
    Zip,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReadingDirection {
    LeftToRight,
    RightToLeft,
}

#[derive(Debug, Clone)]
pub struct Title {
    pub id: String,
    pub series_id: String,
    pub file_path: String,
    pub file_format: FileFormat,
    pub original_filename: String,
    pub display_title: String,
    pub volume_number: Option<u32>,
    pub reading_direction: ReadingDirection,
    /// Orden definitivo dentro de la serie — lo decide el usuario en la
    /// pantalla de confirmación (reordenar a mano), no es el mismo
    /// campo que `volume_number` (que es solo una pista detectada).
    pub position: u32,
}
