import { Component, signal } from '@angular/core';
import { RouterOutlet } from '@angular/router';
import { invoke } from '@tauri-apps/api/core';

interface TitleDto {
  id: string;
  series_id: string;
  file_path: string;
  file_format: string;
  original_filename: string;
  display_title: string;
  volume_number: number | null;
  reading_direction: string;
}

interface SeriesDto {
  id: string;
  name: string;
  display_order: number;
  titles: TitleDto[];
}

@Component({
  selector: 'app-root',
  imports: [RouterOutlet],
  templateUrl: './app.html',
  styleUrl: './app.css'
})
export class App {
  protected readonly title = signal('Longbox');
  protected readonly rootPath = signal(String.raw`C:\library\comics`);
  protected readonly series = signal<SeriesDto[]>([]);
  protected readonly error = signal<string | null>(null);
  protected readonly scanning = signal(false);

  setRootPath(value: string): void {
    this.rootPath.set(value);
  }

  async scan(): Promise<void> {
    this.scanning.set(true);
    this.error.set(null);
    try {
      const result = await invoke<SeriesDto[]>('scan_library', { rootPath: this.rootPath() });
      this.series.set(result);
    } catch (err) {
      this.error.set(String(err));
    } finally {
      this.scanning.set(false);
    }
  }
}
