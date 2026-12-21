import { convertFileSrc } from '@tauri-apps/api/core';
import { SeriesDto } from './library.types';

/** Una portada puede ser una URL pegada o una ruta local elegida con el diálogo nativo. */
export function resolveCoverSrc(cover: string | undefined | null): string | null {
  if (!cover) return null;
  if (/^https?:\/\//i.test(cover)) return cover;
  return convertFileSrc(cover);
}

/** Fracción 0..1 de páginas leídas sobre el total de la serie (solo cuenta títulos ya abiertos). */
export function seriesReadFraction(series: SeriesDto): number {
  let read = 0;
  let total = 0;
  for (const t of series.titles) {
    if (t.progress) {
      read += Math.min(t.progress.current_page, t.progress.total_pages);
      total += t.progress.total_pages;
    }
  }
  if (total === 0) return 0;
  return Math.max(0, Math.min(1, read / total));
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

/** A qué título (y si procede página) continuar leyendo al tocar la portada. */
export function continueReadingTitleId(series: SeriesDto): string | null {
  const sorted = [...series.titles].sort((a, b) => a.position - b.position);
  if (sorted.length === 0) return null;

  const inProgress = sorted.find(
    (t) => t.progress && t.progress.current_page < t.progress.total_pages
  );
  if (inProgress) return inProgress.id;

  const neverOpened = sorted.find((t) => !t.progress);
  if (neverOpened) return neverOpened.id;

  return sorted[sorted.length - 1].id;
}
