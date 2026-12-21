import { Component, OnInit, inject, signal } from '@angular/core';
import { ActivatedRoute, RouterLink } from '@angular/router';
import { LucideArrowLeft, LucideChevronDown, LucideChevronUp } from '@lucide/angular';
import { LibraryService } from '../../library';
import { ReadingDirection, SeriesDto, TitleDto } from '../../library.types';
import { resolveCoverSrc } from '../../series-progress';

@Component({
  selector: 'app-series-page',
  imports: [RouterLink, LucideArrowLeft, LucideChevronUp, LucideChevronDown],
  templateUrl: './series-page.html',
  styleUrl: './series-page.css'
})
export class SeriesPage implements OnInit {
  private readonly route = inject(ActivatedRoute);
  private readonly library = inject(LibraryService);

  protected readonly resolveCoverSrc = resolveCoverSrc;

  protected readonly series = signal<SeriesDto | null>(null);
  protected readonly titles = signal<TitleDto[]>([]);
  protected readonly coverInput = signal('');
  protected readonly loading = signal(true);
  protected readonly saving = signal(false);
  protected readonly error = signal<string | null>(null);

  async ngOnInit(): Promise<void> {
    const id = this.route.snapshot.paramMap.get('id');
    if (!id) {
      this.error.set('Falta el id de la serie');
      this.loading.set(false);
      return;
    }
    try {
      if (this.library.library().length === 0) {
        await this.library.refresh();
      }
      const found = this.library.library().find((s) => s.id === id);
      if (!found) {
        this.error.set('Serie no encontrada');
        return;
      }
      this.series.set(found);
      this.titles.set([...found.titles].sort((a, b) => a.position - b.position));
      this.coverInput.set(found.cover ?? '');
    } finally {
      this.loading.set(false);
    }
  }

  setDisplayTitle(titleId: string, value: string): void {
    this.titles.update((all) => all.map((t) => (t.id === titleId ? { ...t, display_title: value } : t)));
  }

  setReadingDirection(titleId: string, value: ReadingDirection): void {
    this.titles.update((all) => all.map((t) => (t.id === titleId ? { ...t, reading_direction: value } : t)));
  }

  moveUp(index: number): void {
    this.swap(index, index - 1);
  }

  moveDown(index: number): void {
    this.swap(index, index + 1);
  }

  private swap(a: number, b: number): void {
    const list = this.titles();
    if (a < 0 || b < 0 || a >= list.length || b >= list.length) return;
    const next = [...list];
    [next[a], next[b]] = [next[b], next[a]];
    this.titles.set(next);
  }

  setCoverUrl(value: string): void {
    this.coverInput.set(value.trim());
  }

  async pickCoverFile(): Promise<void> {
    const path = await this.library.pickImageFile();
    if (!path) return;
    this.coverInput.set(path);
  }

  async saveChanges(): Promise<void> {
    const series = this.series();
    if (!series) return;
    this.saving.set(true);
    this.error.set(null);
    try {
      const cover = this.coverInput() || undefined;
      const titles = this.titles().map((t, index) => ({ ...t, position: index }));
      await this.library.save([{ ...series, cover, titles }]);
      await this.library.refresh();
    } catch (err) {
      this.error.set(String(err));
    } finally {
      this.saving.set(false);
    }
  }
}
