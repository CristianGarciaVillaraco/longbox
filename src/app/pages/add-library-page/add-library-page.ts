import { Component, OnInit, computed, inject, signal } from '@angular/core';
import { Router } from '@angular/router';
import { LucideChevronDown, LucideChevronUp, LucidePlus, LucideX } from '@lucide/angular';
import { LibraryService } from '../../library';
import { FileFormat, ReadingDirection, SeriesDto, TitleDto } from '../../library.types';

interface DraftTitle {
  id: string;
  file_path: string;
  file_format: FileFormat;
  original_filename: string;
  display_title: string;
  volume_number: number | null;
  reading_direction: ReadingDirection;
  series_name: string;
  position: number;
}

interface DraftGroup {
  name: string;
  titles: DraftTitle[];
}

/** Reescanear una carpeta ya añadida antes propone, para CADA archivo,
 *  una agrupación desde cero (nombre de serie por carpeta, orden por
 *  nombre de archivo, sentido de lectura por defecto) — si se guardara
 *  tal cual, cualquier personalización ya hecha en el detalle de la
 *  serie (renombrado, reordenado a mano, sentido de lectura) se
 *  perdería para TODOS los tomos de esa serie, no solo los nuevos. Para
 *  los tomos que ya existían (mismo id = misma ruta de archivo) se
 *  recupera lo ya guardado en vez de lo recién escaneado; los tomos de
 *  verdad nuevos heredan el nombre de serie y el sentido de lectura ya
 *  establecidos, y se añaden al final en vez de renumerar todo. */
function toDrafts(
  seriesList: SeriesDto[],
  existingSeriesById: Map<string, SeriesDto>,
  existingTitleById: Map<string, TitleDto>
): DraftTitle[] {
  return seriesList.flatMap((serie) => {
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
          id: t.id,
          file_path: t.file_path,
          file_format: t.file_format,
          original_filename: t.original_filename,
          display_title: existing.display_title,
          volume_number: t.volume_number,
          reading_direction: existing.reading_direction,
          series_name: existingSeriesById.get(existing.series_id)?.name ?? serie.name,
          position: existing.position
        };
      }
      return {
        id: t.id,
        file_path: t.file_path,
        file_format: t.file_format,
        original_filename: t.original_filename,
        display_title: t.display_title,
        volume_number: t.volume_number,
        reading_direction: fallbackDirection,
        series_name: existingSeries?.name ?? serie.name,
        position: nextNewPosition++
      };
    });
  });
}

@Component({
  selector: 'app-add-library-page',
  imports: [LucideX, LucidePlus, LucideChevronUp, LucideChevronDown],
  templateUrl: './add-library-page.html',
  styleUrl: './add-library-page.css'
})
export class AddLibraryPage implements OnInit {
  private readonly library = inject(LibraryService);
  private readonly router = inject(Router);

  protected readonly roots = signal<string[]>([]);
  protected readonly drafts = signal<DraftTitle[]>([]);
  protected readonly covers = signal<Record<string, string>>({});
  protected readonly scanning = signal(false);
  protected readonly saving = signal(false);
  protected readonly error = signal<string | null>(null);
  protected readonly scanned = signal(false);

  protected readonly groups = computed<DraftGroup[]>(() => {
    const byName = new Map<string, DraftTitle[]>();
    for (const draft of this.drafts()) {
      const list = byName.get(draft.series_name) ?? [];
      list.push(draft);
      byName.set(draft.series_name, list);
    }
    return [...byName.entries()]
      .sort(([a], [b]) => a.toLowerCase().localeCompare(b.toLowerCase()))
      .map(([name, titles]) => ({
        name,
        titles: [...titles].sort((a, b) => a.position - b.position)
      }));
  });

  async ngOnInit(): Promise<void> {
    this.roots.set(await this.library.loadRoots());
  }

  async addRootViaDialog(): Promise<void> {
    const path = await this.library.pickFolder();
    if (!path) return;
    await this.library.addRoot(path);
    this.roots.set(await this.library.loadRoots());
  }

  async removeRootClick(path: string): Promise<void> {
    await this.library.removeRoot(path);
    this.roots.set(await this.library.loadRoots());
  }

  async scan(rootPath: string): Promise<void> {
    this.scanning.set(true);
    this.error.set(null);
    try {
      if (this.library.library().length === 0) {
        await this.library.refresh();
      }
      const existingSeriesById = new Map(this.library.library().map((s) => [s.id, s]));
      const existingTitleById = new Map<string, TitleDto>(
        this.library.library().flatMap((s) => s.titles.map((t) => [t.id, t] as const))
      );

      const result = await this.library.scan(rootPath);
      this.drafts.set(toDrafts(result, existingSeriesById, existingTitleById));
      this.covers.set({});
      this.scanned.set(true);
    } catch (err) {
      this.error.set(String(err));
    } finally {
      this.scanning.set(false);
    }
  }

  renameSeries(oldName: string, newName: string): void {
    const trimmed = newName.trim();
    if (!trimmed || trimmed === oldName) return;
    this.drafts.update((all) =>
      all.map((d) => (d.series_name === oldName ? { ...d, series_name: trimmed } : d))
    );
    this.covers.update((all) => {
      if (!(oldName in all)) return all;
      const { [oldName]: cover, ...rest } = all;
      return { ...rest, [trimmed]: cover };
    });
  }

  moveTitle(titleId: string, newSeriesName: string): void {
    const trimmed = newSeriesName.trim();
    if (!trimmed) return;
    this.drafts.update((all) =>
      all.map((d) => (d.id === titleId ? { ...d, series_name: trimmed } : d))
    );
  }

  setDisplayTitle(titleId: string, value: string): void {
    this.drafts.update((all) =>
      all.map((d) => (d.id === titleId ? { ...d, display_title: value } : d))
    );
  }

  setReadingDirection(titleId: string, value: ReadingDirection): void {
    this.drafts.update((all) =>
      all.map((d) => (d.id === titleId ? { ...d, reading_direction: value } : d))
    );
  }

  moveUp(group: DraftGroup, index: number): void {
    this.swapPositions(group, index, index - 1);
  }

  moveDown(group: DraftGroup, index: number): void {
    this.swapPositions(group, index, index + 1);
  }

  private swapPositions(group: DraftGroup, a: number, b: number): void {
    if (a < 0 || b < 0 || a >= group.titles.length || b >= group.titles.length) return;
    const idA = group.titles[a].id;
    const idB = group.titles[b].id;
    const posA = group.titles[a].position;
    const posB = group.titles[b].position;
    this.drafts.update((all) =>
      all.map((d) => {
        if (d.id === idA) return { ...d, position: posB };
        if (d.id === idB) return { ...d, position: posA };
        return d;
      })
    );
  }

  setCoverUrl(seriesName: string, url: string): void {
    this.covers.update((all) => ({ ...all, [seriesName]: url.trim() }));
  }

  async pickCoverFile(seriesName: string): Promise<void> {
    const path = await this.library.pickImageFile();
    if (!path) return;
    this.covers.update((all) => ({ ...all, [seriesName]: path }));
  }

  async confirmAndSave(): Promise<void> {
    this.saving.set(true);
    this.error.set(null);
    try {
      const seriesList: SeriesDto[] = this.groups().map((group, index) => ({
        id: group.name,
        name: group.name,
        display_order: index,
        cover: this.covers()[group.name] || undefined,
        titles: group.titles.map((t, titleIndex) => ({
          id: t.id,
          series_id: group.name,
          file_path: t.file_path,
          file_format: t.file_format,
          original_filename: t.original_filename,
          display_title: t.display_title,
          volume_number: t.volume_number,
          reading_direction: t.reading_direction,
          position: titleIndex
        }))
      }));
      await this.library.save(seriesList);
      await this.router.navigateByUrl('/');
    } catch (err) {
      this.error.set(String(err));
    } finally {
      this.saving.set(false);
    }
  }
}
