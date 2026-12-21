import { Component, computed, inject, signal } from '@angular/core';
import { Router, RouterLink } from '@angular/router';
import { LibraryService } from '../../library';
import { FileFormat, ReadingDirection, SeriesDto } from '../../library.types';

interface DraftTitle {
  id: string;
  file_path: string;
  file_format: FileFormat;
  original_filename: string;
  display_title: string;
  volume_number: number | null;
  reading_direction: ReadingDirection;
  series_name: string;
}

interface DraftGroup {
  name: string;
  titles: DraftTitle[];
}

function toDrafts(seriesList: SeriesDto[]): DraftTitle[] {
  return seriesList.flatMap((serie) =>
    serie.titles.map((t) => ({
      id: t.id,
      file_path: t.file_path,
      file_format: t.file_format,
      original_filename: t.original_filename,
      display_title: t.display_title,
      volume_number: t.volume_number,
      reading_direction: t.reading_direction,
      series_name: serie.name
    }))
  );
}

@Component({
  selector: 'app-add-library-page',
  imports: [RouterLink],
  templateUrl: './add-library-page.html',
  styleUrl: './add-library-page.css'
})
export class AddLibraryPage {
  private readonly library = inject(LibraryService);
  private readonly router = inject(Router);

  protected readonly rootPath = signal(String.raw`C:\library\comics`);
  protected readonly drafts = signal<DraftTitle[]>([]);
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
        titles: [...titles].sort((a, b) => {
          if (a.volume_number != null && b.volume_number != null) {
            return a.volume_number - b.volume_number;
          }
          if (a.volume_number != null) return -1;
          if (b.volume_number != null) return 1;
          return a.original_filename.localeCompare(b.original_filename);
        })
      }));
  });

  setRootPath(value: string): void {
    this.rootPath.set(value);
  }

  async scan(): Promise<void> {
    this.scanning.set(true);
    this.error.set(null);
    try {
      const result = await this.library.scan(this.rootPath());
      this.drafts.set(toDrafts(result));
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

  async confirmAndSave(): Promise<void> {
    this.saving.set(true);
    this.error.set(null);
    try {
      const seriesList: SeriesDto[] = this.groups().map((group, index) => ({
        id: group.name,
        name: group.name,
        display_order: index,
        titles: group.titles.map((t) => ({
          id: t.id,
          series_id: group.name,
          file_path: t.file_path,
          file_format: t.file_format,
          original_filename: t.original_filename,
          display_title: t.display_title,
          volume_number: t.volume_number,
          reading_direction: t.reading_direction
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
