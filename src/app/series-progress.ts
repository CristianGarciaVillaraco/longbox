import { convertFileSrc } from '@tauri-apps/api/core';
import { SeriesDto, TitleDto } from './library.types';

export interface MergedTitle extends Omit<TitleDto, 'progress'> {
  series_name: string;
}

/** Reescanear una carpeta ya añadida propone, para CADA archivo, una
 *  agrupación desde cero (nombre de serie por carpeta, orden por
 *  nombre de archivo, sentido de lectura por defecto). Guardado tal
 *  cual, borraría cualquier personalización ya hecha en el detalle de
 *  la serie para TODOS sus tomos, no solo los nuevos — bug real
 *  encontrado probando contra la biblioteca real. Usado tanto por el
 *  flujo de confirmación de "Añadir biblioteca" como por el refresco
 *  rápido sin confirmación de la biblioteca. */
export function mergeScannedTitles(
  scannedSeries: SeriesDto[],
  existingSeriesById: Map<string, SeriesDto>,
  existingTitleById: Map<string, TitleDto>,
): MergedTitle[] {
  return scannedSeries.flatMap((serie) => {
    const existingSeries = existingSeriesById.get(serie.id);
    const maxExistingPosition = existingSeries
      ? Math.max(-1, ...existingSeries.titles.map((t) => t.position))
      : -1;
    const fallbackDirection = existingSeries?.titles[0]?.reading_direction ?? 'ltr';
    let nextNewPosition = maxExistingPosition + 1;

    return serie.titles.map((t) => {
      const existing = existingTitleById.get(t.id);
      if (existing) {
        return {
          id: existing.id,
          series_id: existing.series_id,
          file_path: existing.file_path,
          file_format: existing.file_format,
          original_filename: existing.original_filename,
          display_title: existing.display_title,
          volume_number: t.volume_number,
          reading_direction: existing.reading_direction,
          position: existing.position,
          series_name: existingSeriesById.get(existing.series_id)?.name ?? serie.name,
        };
      }
      return {
        id: t.id,
        series_id: serie.id,
        file_path: t.file_path,
        file_format: t.file_format,
        original_filename: t.original_filename,
        display_title: t.display_title,
        volume_number: t.volume_number,
        reading_direction: fallbackDirection,
        position: nextNewPosition++,
        series_name: existingSeries?.name ?? serie.name,
      };
    });
  });
}

/** Una portada puede ser una URL pegada o una ruta local elegida con el diálogo nativo. */
export function resolveCoverSrc(cover: string | undefined | null): string | null {
  if (!cover) return null;
  if (/^https?:\/\//i.test(cover)) return cover;
  return convertFileSrc(cover);
}

/** A qué tomo volver al tocar la portada: el tocado más recientemente
 *  (`updated_at`), sin más — es solo "dónde estaba", no qué se ha
 *  terminado (eso lo decide cada tomo por su cuenta, ver
 *  `isTitleFinished`). Saltar a mirar un tomo anterior solo mueve el
 *  punto de retomada, no marca ni desmarca tomos como terminados. */
function currentBookmark(series: SeriesDto): { index: number; title: TitleDto } | null {
  const sorted = [...series.titles].sort((a, b) => a.position - b.position);
  const touched = sorted.filter((t) => t.progress);
  if (touched.length === 0) return null;

  const latest = touched.reduce((a, b) =>
    (b.progress?.updated_at ?? '') > (a.progress?.updated_at ?? '') ? b : a,
  );
  const index = sorted.findIndex((t) => t.id === latest.id);
  return { index, title: latest };
}

/** Un tomo cuenta como terminado solo al llegar de verdad a su última
 *  página — el mismo criterio que el check de "terminado" en ajustes de
 *  la serie, no un porcentaje aparte que había que explicar cada vez. */
export function isTitleFinished(title: TitleDto): boolean {
  return !!title.progress && title.progress.current_page >= title.progress.total_pages;
}

export type SeriesStatus = 'unread' | 'in-progress' | 'finished';

/** Estado de la serie para el filtro de la biblioteca, a partir de los
 *  tomos terminados de verdad: sin ninguno abierto, con alguno pero no
 *  todos terminados, o con todos terminados. */
export function seriesStatus(series: SeriesDto): SeriesStatus {
  if (series.titles.length === 0 || !series.titles.some((t) => t.progress)) return 'unread';
  return series.titles.every((t) => isTitleFinished(t)) ? 'finished' : 'in-progress';
}

function seriesLastActivity(series: SeriesDto): string | null {
  let latest: string | null = null;
  for (const t of series.titles) {
    const ts = t.progress?.updated_at;
    if (ts && (!latest || ts > latest)) latest = ts;
  }
  return latest;
}

/** La serie leída más recientemente primero; sin actividad, al final por orden de alta. */
export function sortSeriesForCatalog(series: SeriesDto[]): SeriesDto[] {
  return [...series].sort((a, b) => {
    const aTs = seriesLastActivity(a);
    const bTs = seriesLastActivity(b);
    if (aTs && bTs) return bTs.localeCompare(aTs);
    if (aTs) return -1;
    if (bTs) return 1;
    return a.display_order - b.display_order;
  });
}

/** A qué título continuar leyendo al tocar la portada: la marca lineal
 *  de la serie (ver `currentBookmark`), sin intentar adivinar "el
 *  siguiente" aunque esa marca ya esté terminada — si se vuelve a abrir
 *  un tomo ya leído (por ejemplo para consultarlo), es ahí donde se debe
 *  retomar, no en el de después. */
export function continueReadingTitleId(series: SeriesDto): string | null {
  const sorted = [...series.titles].sort((a, b) => a.position - b.position);
  if (sorted.length === 0) return null;

  const bookmark = currentBookmark(series);
  return bookmark ? bookmark.title.id : sorted[0].id;
}
