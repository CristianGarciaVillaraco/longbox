export type FileFormat = 'pdf' | 'rar' | 'zip';
export type ReadingDirection = 'ltr' | 'rtl';

export interface ProgressDto {
  title_id: string;
  current_page: number;
  total_pages: number;
  updated_at?: string;
}

export interface TitleDto {
  id: string;
  series_id: string;
  file_path: string;
  file_format: FileFormat;
  original_filename: string;
  display_title: string;
  volume_number: number | null;
  reading_direction: ReadingDirection;
  position: number;
  progress?: ProgressDto;
}

export interface SeriesDto {
  id: string;
  name: string;
  display_order: number;
  cover?: string;
  titles: TitleDto[];
}

export interface ImportResultDto {
  destination_root: string;
  pending_image_groups: string[];
}

export interface ImportSummaryDto {
  series: number;
  titles: number;
  roots: number;
}

export interface RootRemapSummaryDto {
  series: number;
  titles: number;
}
