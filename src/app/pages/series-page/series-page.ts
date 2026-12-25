import {
  CdkDrag,
  CdkDragDrop,
  CdkDragPreview,
  CdkDropList,
  moveItemInArray,
} from '@angular/cdk/drag-drop';
import { Component, HostListener, OnInit, computed, inject, signal } from '@angular/core';
import { ActivatedRoute, Router, RouterLink } from '@angular/router';
import {
  LucideArrowLeft,
  LucideCheck,
  LucideChevronDown,
  LucideGripVertical,
  LucideTrash2,
} from '@lucide/angular';
import { LibraryService } from '../../library';
import { ReadingDirection, SeriesDto, TitleDto } from '../../library.types';
import { continueReadingTitleId, isTitleFinished, resolveCoverSrc } from '../../series-progress';

const DIRECTION_LABELS: Record<ReadingDirection, string> = {
  ltr: 'Occidental (izquierda a derecha)',
  rtl: 'Manga (derecha a izquierda)',
};

@Component({
  selector: 'app-series-page',
  imports: [
    RouterLink,
    LucideArrowLeft,
    LucideGripVertical,
    LucideCheck,
    LucideChevronDown,
    LucideTrash2,
    CdkDropList,
    CdkDrag,
    CdkDragPreview,
  ],
  templateUrl: './series-page.html',
  styleUrl: './series-page.css',
})
export class SeriesPage implements OnInit {
  private readonly route = inject(ActivatedRoute);
  private readonly library = inject(LibraryService);
  private readonly router = inject(Router);

  protected readonly resolveCoverSrc = resolveCoverSrc;

  protected readonly series = signal<SeriesDto | null>(null);
  protected readonly titles = signal<TitleDto[]>([]);
  protected readonly coverInput = signal('');
  protected readonly seriesName = signal('');
  protected readonly readingDirection = signal<ReadingDirection>('ltr');
  protected readonly directionMenuOpen = signal(false);
  protected readonly loading = signal(true);
  protected readonly saving = signal(false);
  protected readonly justSaved = signal(false);
  protected readonly error = signal<string | null>(null);

  protected readonly directionOptions: { value: ReadingDirection; label: string }[] = [
    { value: 'ltr', label: DIRECTION_LABELS.ltr },
    { value: 'rtl', label: DIRECTION_LABELS.rtl },
  ];

  protected readonly readingDirectionLabel = computed(
    () => DIRECTION_LABELS[this.readingDirection()],
  );

  protected readonly currentlyReading = computed(() => {
    const series = this.series();
    if (!series) return null;
    const live = { ...series, titles: this.titles() };
    const titleId = continueReadingTitleId(live);
    const title = this.titles().find((t) => t.id === titleId);
    if (!title) return null;
    return {
      displayTitle: title.display_title,
      page: title.progress?.current_page ?? null,
      total: title.progress?.total_pages ?? null,
    };
  });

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
      const sorted = [...found.titles].sort((a, b) => a.position - b.position);
      this.titles.set(sorted);
      this.coverInput.set(found.cover ?? '');
      this.seriesName.set(found.name);
      this.readingDirection.set(sorted[0]?.reading_direction ?? 'ltr');
    } finally {
      this.loading.set(false);
    }
  }

  isFinished(title: TitleDto): boolean {
    return isTitleFinished(title);
  }

  setDisplayTitle(titleId: string, value: string): void {
    this.titles.update((all) =>
      all.map((t) => (t.id === titleId ? { ...t, display_title: value } : t)),
    );
    void this.persist();
  }

  toggleDirectionMenu(event: Event): void {
    event.stopPropagation();
    this.directionMenuOpen.update((open) => !open);
  }

  @HostListener('document:click')
  closeDirectionMenu(): void {
    this.directionMenuOpen.set(false);
  }

  setSeriesReadingDirection(value: ReadingDirection): void {
    this.readingDirection.set(value);
    this.directionMenuOpen.set(false);
    void this.persist();
  }

  /** El archivo en disco no se toca — solo desaparece de la biblioteca,
   *  para siempre: aunque reescanees la carpeta que lo contiene, no
   *  vuelve a aparecer (ver `filter_excluded` en el backend). */
  async deleteTitle(title: TitleDto): Promise<void> {
    const sure = confirm(
      `¿Quitar "${title.display_title}" de la biblioteca? El archivo no se borra del disco, pero no volverá a aparecer aunque reescanees esta carpeta.`,
    );
    if (!sure) return;

    try {
      await this.library.deleteTitle(title.id);
      await this.library.refresh();
      const remaining = this.titles().filter((t) => t.id !== title.id);
      this.titles.set(remaining);
      if (remaining.length === 0) {
        await this.router.navigateByUrl('/');
      }
    } catch (err) {
      this.error.set(String(err));
    }
  }

  drop(event: CdkDragDrop<TitleDto[]>): void {
    const next = [...this.titles()];
    moveItemInArray(next, event.previousIndex, event.currentIndex);
    this.titles.set(next);
    void this.persist();
  }

  setCoverUrl(value: string): void {
    this.coverInput.set(value.trim());
    void this.persist();
  }

  setSeriesName(value: string): void {
    this.seriesName.set(value.trim());
    void this.persist();
  }

  async pickCoverFile(): Promise<void> {
    const path = await this.library.pickImageFile();
    if (!path) return;
    this.coverInput.set(path);
    void this.persist();
  }

  /** Cada acción (reordenar, renombrar, cambiar portada/sentido de
   *  lectura) se guarda sola — sin botón "Guardar cambios" explícito,
   *  por petición directa del usuario. */
  private async persist(): Promise<void> {
    const series = this.series();
    if (!series) return;
    this.saving.set(true);
    this.error.set(null);
    try {
      const cover = this.coverInput() || undefined;
      const name = this.seriesName() || series.name;
      const direction = this.readingDirection();
      const titles = this.titles().map((t, index) => ({
        ...t,
        position: index,
        reading_direction: direction,
      }));
      await this.library.save([{ ...series, name, cover, titles }]);
      await this.library.refresh();
      this.justSaved.set(true);
      setTimeout(() => this.justSaved.set(false), 1200);
    } catch (err) {
      this.error.set(String(err));
    } finally {
      this.saving.set(false);
    }
  }
}
