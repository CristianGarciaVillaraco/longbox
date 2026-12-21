export type FileFormat = 'pdf' | 'rar' | 'zip';
export type ReadingDirection = 'ltr' | 'rtl';

export interface TitleDto {
  id: string;
  series_id: string;
  file_path: string;
  file_format: FileFormat;
  original_filename: string;
  display_title: string;
  volume_number: number | null;
  reading_direction: ReadingDirection;
}

export interface SeriesDto {
  id: string;
  name: string;
  display_order: number;
  titles: TitleDto[];
}

export interface ProgressDto {
  title_id: string;
  current_page: number;
  total_pages: number;
}
