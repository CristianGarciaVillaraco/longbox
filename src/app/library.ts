import { Injectable, signal } from '@angular/core';
import { invoke } from '@tauri-apps/api/core';
import { open } from '@tauri-apps/plugin-dialog';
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

  async setSeriesCover(seriesId: string, cover: string | null): Promise<void> {
    await invoke('set_series_cover', { seriesId, cover });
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

  async loadRoots(): Promise<string[]> {
    return invoke<string[]>('load_roots');
  }

  async addRoot(path: string): Promise<void> {
    await invoke('add_root', { path });
  }

  async removeRoot(path: string): Promise<void> {
    await invoke('remove_root', { path });
  }

  /** Abre el selector nativo de carpetas; null si el usuario cancela. */
  async pickFolder(): Promise<string | null> {
    const result = await open({ directory: true, multiple: false });
    return typeof result === 'string' ? result : null;
  }

  /** Abre el selector nativo de archivos de imagen; null si cancela. */
  async pickImageFile(): Promise<string | null> {
    const result = await open({
      multiple: false,
      filters: [{ name: 'Imagen', extensions: ['png', 'jpg', 'jpeg', 'webp', 'gif'] }]
    });
    return typeof result === 'string' ? result : null;
  }

  async getSetting(key: string): Promise<string | null> {
    return invoke<string | null>('get_setting', { key });
  }

  async setSetting(key: string, value: string): Promise<void> {
    await invoke('set_setting', { key, value });
  }

  /** Guarda una captura de página; devuelve la ruta final en disco. */
  async saveScreenshot(folder: string, seriesName: string, fileName: string, dataBase64: string): Promise<string> {
    return invoke<string>('save_screenshot', { folder, seriesName, fileName, dataBase64 });
  }

  /** Imágenes sueltas (no recursivo) de una carpeta, en orden natural. */
  async scanImageFolder(folder: string): Promise<string[]> {
    return invoke<string[]>('scan_image_folder', { folder });
  }

  /** Construye un PDF por grupo en esa misma carpeta; devuelve las rutas creadas. */
  async buildPdfsFromImages(
    folder: string,
    groups: { name: string; files: string[] }[],
    addToLibrary: boolean
  ): Promise<string[]> {
    return invoke<string[]>('build_pdfs_from_images', { folder, groups, addToLibrary });
  }
}
