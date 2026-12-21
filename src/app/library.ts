import { Injectable, signal } from '@angular/core';
import { invoke } from '@tauri-apps/api/core';
import { ProgressDto, SeriesDto, TitleDto } from './library.types';

/** Capa fina sobre los comandos Tauri — ningún componente llama a `invoke` directamente. */
@Injectable({ providedIn: 'root' })
export class LibraryService {
  readonly library = signal<SeriesDto[]>([]);
  readonly loading = signal(false);
  readonly error = signal<string | null>(null);

  async scan(rootPath: string): Promise<SeriesDto[]> {
    return invoke<SeriesDto[]>('scan_library', { rootPath });
  }

  async save(seriesList: SeriesDto[]): Promise<void> {
    await invoke('save_library', { seriesList });
  }

  async refresh(): Promise<void> {
    this.loading.set(true);
    this.error.set(null);
    try {
      this.library.set(await invoke<SeriesDto[]>('load_library'));
    } catch (err) {
      this.error.set(String(err));
    } finally {
      this.loading.set(false);
    }
  }

  async getTitle(id: string): Promise<TitleDto | null> {
    return invoke<TitleDto | null>('get_title', { titleId: id });
  }

  async listPages(filePath: string): Promise<string[]> {
    return invoke<string[]>('list_pages', { filePath });
  }

  async readPageBase64(filePath: string, pageName: string): Promise<string> {
    return invoke<string>('read_page', { filePath, pageName });
  }

  async saveProgress(progress: ProgressDto): Promise<void> {
    await invoke('save_progress', { progress });
  }

  async loadProgress(titleId: string): Promise<ProgressDto | null> {
    return invoke<ProgressDto | null>('load_progress', { titleId });
  }
}
