import { Injectable, signal } from '@angular/core';
import { convertFileSrc, invoke } from '@tauri-apps/api/core';
import { open, save } from '@tauri-apps/plugin-dialog';
import {
  ImportResultDto,
  ImportSummaryDto,
  ProgressDto,
  RootRemapSummaryDto,
  SeriesDto,
  TitleDto,
} from './library.types';
import { mergeScannedTitles } from './series-progress';

function arrayBufferToBase64(buffer: ArrayBuffer): string {
  let binary = '';
  const bytes = new Uint8Array(buffer);
  const chunkSize = 0x8000;
  for (let i = 0; i < bytes.length; i += chunkSize) {
    binary += String.fromCharCode(...bytes.subarray(i, i + chunkSize));
  }
  return btoa(binary);
}

/** Capa fina sobre los comandos Tauri — ningún componente llama a `invoke` directamente. */
@Injectable({ providedIn: 'root' })
export class LibraryService {
  readonly library = signal<SeriesDto[]>([]);
  readonly loading = signal(false);
  readonly error = signal<string | null>(null);

  /** Ruta ya importada (arrastrar y soltar en Biblioteca) pendiente de
   *  escanear — `AddLibraryPage` la consume sola en su `ngOnInit` para
   *  caer directo en su pantalla de confirmación de siempre, sin montar
   *  una pantalla nueva solo para esto. */
  readonly pendingImportPath = signal<string | null>(null);

  /** Carpetas de fotos sueltas detectadas en la última importación por
   *  arrastrar y soltar, pendientes de que el usuario revise/reordene sus
   *  páginas antes de empaquetarlas en PDF — `AddLibraryPage` las consume
   *  en su `ngOnInit`, una a una, antes de caer en el escaneo normal. */
  readonly pendingImageGroups = signal<string[]>([]);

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

  /** Versión redimensionada y cacheada en disco de una portada (archivo
   *  local o URL), para que la rejilla de la biblioteca no dependa del
   *  downscaling por defecto del navegador — se ve más nítida reducida
   *  de antemano con un filtro de calidad. Null si falla (el llamador
   *  debe seguir mostrando `resolveCoverSrc(cover)` como alternativa). */
  async cacheCoverSrc(cover: string): Promise<string | null> {
    try {
      if (/^https?:\/\//i.test(cover)) {
        const response = await fetch(cover);
        if (!response.ok) return null;
        const dataBase64 = arrayBufferToBase64(await response.arrayBuffer());
        const cachedPath = await invoke<string>('cache_cover_from_bytes', {
          sourceKey: cover,
          dataBase64,
        });
        return convertFileSrc(cachedPath);
      }
      const cachedPath = await invoke<string>('cache_cover_from_path', { sourcePath: cover });
      return convertFileSrc(cachedPath);
    } catch {
      return null;
    }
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

  /** Reescribe en la base de datos todo lo que colgaba de `oldRoot` para
   *  que pase a colgar de `newRoot` (ids de serie/tomo, file_path,
   *  progreso, exclusiones y la portada de serie si era una ruta local
   *  anidada) — ningún archivo se toca en disco. El backend ya valida
   *  que cada archivo afectado exista en la nueva ubicación antes de
   *  aplicar nada; lanza si falta alguno o si `newRoot` choca con otra
   *  raíz ya configurada. */
  async remapRoot(oldRoot: string, newRoot: string): Promise<RootRemapSummaryDto> {
    return invoke<RootRemapSummaryDto>('remap_library_root', { oldRoot, newRoot });
  }

  /** Vuelca series/tomos/progreso/carpetas raíz/exclusiones a un .json que
   *  el usuario elige dónde guardar; null si cancela el diálogo. Solo sirve
   *  para restaurar si los cómics siguen en las mismas rutas (guarda rutas
   *  absolutas), no para mover la biblioteca a otro equipo. */
  async exportLibrary(): Promise<string | null> {
    const path = await save({
      defaultPath: 'longbox-backup.json',
      filters: [{ name: 'Copia de seguridad de Longbox', extensions: ['json'] }],
    });
    if (!path) return null;
    await invoke('export_library', { path });
    return path;
  }

  /** Restaura un .json exportado con `exportLibrary`; null si el usuario
   *  cancela el diálogo de elegir archivo. */
  async importLibrary(): Promise<ImportSummaryDto | null> {
    const path = await open({
      multiple: false,
      filters: [{ name: 'Copia de seguridad de Longbox', extensions: ['json'] }],
    });
    if (typeof path !== 'string') return null;
    return invoke<ImportSummaryDto>('import_library', { path });
  }

  /** Borra el tomo de verdad (fila + progreso + archivo en disco, y la
   *  serie si se queda vacía) — no un simple "olvidar" reversible. */
  async deleteTitle(titleId: string): Promise<void> {
    await invoke('delete_title', { titleId });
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
      filters: [{ name: 'Imagen', extensions: ['png', 'jpg', 'jpeg', 'webp', 'gif'] }],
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
  async saveScreenshot(
    folder: string,
    seriesName: string,
    fileName: string,
    dataBase64: string,
  ): Promise<string> {
    return invoke<string>('save_screenshot', { folder, seriesName, fileName, dataBase64 });
  }

  /** Imágenes sueltas (no recursivo) de una carpeta, en orden natural. */
  async scanImageFolder(folder: string): Promise<string[]> {
    return invoke<string[]>('scan_image_folder', { folder });
  }

  /** Construye un PDF por grupo en esa misma carpeta; devuelve las rutas
   *  creadas. `deleteSourceImages` borra las fotos originales de cada
   *  grupo tras construir su PDF (usarlo en el import por arrastrar y
   *  soltar; la herramienta "Crear PDF desde imágenes" pasa `false` para
   *  dejarlas disponibles por si el usuario quiere revisarlas después). */
  async buildPdfsFromImages(
    folder: string,
    groups: { name: string; files: string[] }[],
    addToLibrary: boolean,
    deleteSourceImages: boolean,
  ): Promise<string[]> {
    return invoke<string[]>('build_pdfs_from_images', {
      folder,
      groups,
      addToLibrary,
      deleteSourceImages,
    });
  }

  /** Extrae zips/rar anidados sin límite y limpia sobrantes dentro de
   *  `destinationRoot` (ya es una carpeta raíz válida para `scan`). Las
   *  carpetas de imágenes sueltas que encuentre NO se empaquetan a ciegas:
   *  si `packImagesAsPdf`, se devuelven en `pending_image_groups` para que
   *  el usuario revise/reordene sus páginas antes de construir el PDF
   *  (ver `scanImageFolder`/`buildPdfsFromImages`); si no, se dejan tal
   *  cual, sueltas, para el usuario. */
  async importDroppedPaths(
    droppedPaths: string[],
    destinationRoot: string,
    packImagesAsPdf: boolean,
  ): Promise<ImportResultDto> {
    return invoke<ImportResultDto>('import_dropped_paths', {
      droppedPaths,
      destinationRoot,
      packImagesAsPdf,
    });
  }

  /** Reescanea todas las carpetas configuradas y guarda directamente,
   *  sin pantalla de confirmación — para el botón de refresco rápido de
   *  la biblioteca. Usa la misma fusión que "Añadir biblioteca" (ver
   *  `mergeScannedTitles`), así que no pisa personalizaciones ya
   *  hechas: solo añade tomos/series de verdad nuevos. */
  async quickRescan(): Promise<{ newTitles: number; newSeries: number }> {
    const roots = await this.loadRoots();
    const existingLibrary = this.library();
    const existingSeriesById = new Map(existingLibrary.map((s) => [s.id, s]));
    const existingTitleById = new Map<string, TitleDto>(
      existingLibrary.flatMap((s) => s.titles.map((t) => [t.id, t] as const)),
    );

    const bySeriesId = new Map<
      string,
      { name: string; titles: ReturnType<typeof mergeScannedTitles> }
    >();
    for (const root of roots) {
      const scanned = await this.scan(root);
      const merged = mergeScannedTitles(scanned, existingSeriesById, existingTitleById);
      for (const title of merged) {
        const group = bySeriesId.get(title.series_id) ?? { name: title.series_name, titles: [] };
        group.name = title.series_name;
        group.titles.push(title);
        bySeriesId.set(title.series_id, group);
      }
    }

    let newTitles = 0;
    let newSeries = 0;
    let nextDisplayOrder = Math.max(-1, ...existingLibrary.map((s) => s.display_order), -1) + 1;
    const seriesList: SeriesDto[] = [];

    for (const [seriesId, group] of bySeriesId) {
      const existingSeries = existingSeriesById.get(seriesId);
      if (!existingSeries) newSeries++;
      const sortedTitles = [...group.titles].sort((a, b) => a.position - b.position);
      for (const t of sortedTitles) {
        if (!existingTitleById.has(t.id)) newTitles++;
      }
      seriesList.push({
        id: seriesId,
        name: group.name,
        display_order: existingSeries?.display_order ?? nextDisplayOrder++,
        cover: existingSeries?.cover,
        titles: sortedTitles.map((t, index) => ({
          id: t.id,
          series_id: seriesId,
          file_path: t.file_path,
          file_format: t.file_format,
          original_filename: t.original_filename,
          display_title: t.display_title,
          volume_number: t.volume_number,
          reading_direction: t.reading_direction,
          position: index,
        })),
      });
    }

    if (seriesList.length > 0) {
      await this.save(seriesList);
      await this.refresh();
    }

    return { newTitles, newSeries };
  }
}
