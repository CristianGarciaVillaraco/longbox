pub enum FileFormat {
    Pdf,
    Rar,
    Zip,
}

pub enum ReadingDirection {
    LeftToRight,
    RightToLeft,
}

pub struct Title {
    pub id: String,
    pub series_id: String,
    pub file_path: String,
    pub file_format: FileFormat,
    pub original_filename: String,
    pub display_title: String,
    pub volume_number: Option<u32>,
    pub reading_direction: ReadingDirection,
}
