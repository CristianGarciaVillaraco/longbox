import {
  Component,
  HostListener,
  computed,
  inject,
  OnDestroy,
  OnInit,
  signal,
} from '@angular/core';
import { Router, RouterLink } from '@angular/router';
import { getCurrentWebview } from '@tauri-apps/api/webview';
import {
  LucideFilter,
  LucideLibraryBig,
  LucideRefreshCw,
  LucideSearch,
  LucideSearchX,
  LucideSettings,
  LucideUpload,
} from '@lucide/angular';
import { LibraryService } from '../../library';
import {
  continueReadingTitleId,
  resolveCoverSrc,
  seriesStatus,
  sortSeriesForCatalog,
} from '../../series-progress';

type Filter = 'all' | 'unread' | 'in-progress' | 'finished';
type ImportStep = 'idle' | 'choose-root' | 'choose-format' | 'importing';

const PAGE_SIZE = 12;

function hashHue(text: string): number {
  let hash = 0;
  for (let i = 0; i < text.length; i++) {
    hash = (hash * 31 + text.charCodeAt(i)) >>> 0;
  }
  return hash % 360;
}

@Component({
  selector: 'app-library-page',
  imports: [
    RouterLink,
    LucideFilter,
    LucideSettings,
    LucideLibraryBig,
    LucideSearchX,
    LucideSearch,
    LucideRefreshCw,
    LucideUpload,
  ],
  templateUrl: './library-page.html',
  styleUrl: './library-page.css',
})
export class LibraryPage implements OnInit, OnDestroy {
  protected readonly library = inject(LibraryService);
  private readonly router = inject(Router);

  protected readonly resolveCoverSrc = resolveCoverSrc;
  protected readonly filter = signal<Filter>('all');
  protected readonly filterMenuOpen = signal(false);
  protected readonly search = signal('');
  protected readonly page = signal(0);
  protected readonly rescanning = signal(false);
  protected readonly rescanMsg = signal<string | null>(null);

  // --- Importar por arrastrar y soltar (solo en esta pantalla) ---
  protected readonly dragActive = signal(false);
  protected readonly importStep = signal<ImportStep>('idle');
  protected readonly importRoots = signal<string[]>([]);
  protected readonly importError = signal<string | null>(null);
  private pendingDroppedPaths: string[] = [];
  private pendingDestinationRoot: string | null = null;
  private unlistenDragDrop: (() => void) | null = null;

  /** Portadas ya redimensionadas/cacheadas en disco, por id de serie —
   *  se rellena en segundo plano (ver `cacheCovers`); hasta entonces (o
   *  si falla) se muestra `resolveCoverSrc(series.cover)` tal cual. */
  private readonly cachedCovers = signal<Record<string, string>>({});

  private readonly allCards = computed(() =>
    sortSeriesForCatalog(this.library.library()).map((series) => ({
      series,
      coverSrc: this.cachedCovers()[series.id] ?? resolveCoverSrc(series.cover),
      status: seriesStatus(series),
      titleCount: series.titles.length,
      hue: hashHue(series.name),
    })),
  );

  protected readonly filteredCards = computed(() => {
    const filter = this.filter();
    const query = this.search().trim().toLowerCase();
    return this.allCards().filter((card) => {
      if (query && !card.series.name.toLowerCase().includes(query)) return false;
      if (filter !== 'all') return card.status === filter;
      return true;
    });
  });

  protected readonly totalPages = computed(() =>
    Math.max(1, Math.ceil(this.filteredCards().length / PAGE_SIZE)),
  );

  protected readonly cards = computed(() => {
    const start = this.page() * PAGE_SIZE;
    return this.filteredCards().slice(start, start + PAGE_SIZE);
  });

  async ngOnInit(): Promise<void> {
    void this.library.refresh().then(() => this.cacheCovers());
    this.unlistenDragDrop = await getCurrentWebview().onDragDropEvent((event) => {
      if (event.payload.type === 'enter' || event.payload.type === 'over') {
        this.dragActive.set(true);
      } else if (event.payload.type === 'leave') {
        this.dragActive.set(false);
      } else if (event.payload.type === 'drop') {
        this.dragActive.set(false);
        void this.handleDrop(event.payload.paths);
      }
    });
  }

  ngOnDestroy(): void {
    this.unlistenDragDrop?.();
  }

  /** Arrastrar una carpeta/zip (posiblemente con zips anidados) aquí la
   *  extrae/limpia/convierte y cae en la MISMA pantalla de confirmación
   *  que "Añadir biblioteca" (ver `LibraryService.pendingImportPath`), en
   *  vez de una pantalla nueva solo para esto. */
  private async handleDrop(paths: string[]): Promise<void> {
    this.importError.set(null);
    this.pendingDroppedPaths = paths;

    const roots = await this.library.loadRoots();
    if (roots.length === 0) {
      this.importError.set('Configura antes una carpeta en Ajustes · Biblioteca.');
      return;
    }
    if (roots.length === 1) {
      this.pendingDestinationRoot = roots[0];
      this.importStep.set('choose-format');
      return;
    }
    this.importRoots.set(roots);
    this.importStep.set('choose-root');
  }

  chooseImportRoot(root: string): void {
    this.pendingDestinationRoot = root;
    this.importStep.set('choose-format');
  }

  async chooseImportFormat(packImagesAsPdf: boolean): Promise<void> {
    const destinationRoot = this.pendingDestinationRoot;
    if (!destinationRoot) return;
    this.importStep.set('importing');
    try {
      const result = await this.library.importDroppedPaths(
        this.pendingDroppedPaths,
        destinationRoot,
        packImagesAsPdf,
      );
      this.library.pendingImportPath.set(result.destination_root);
      this.library.pendingImageGroups.set(result.pending_image_groups);
      this.importStep.set('idle');
      await this.router.navigateByUrl('/import');
    } catch (err) {
      this.importError.set(String(err));
      this.importStep.set('idle');
    }
  }

  cancelImport(): void {
    this.importStep.set('idle');
    this.pendingDroppedPaths = [];
    this.pendingDestinationRoot = null;
  }

  /** Dispara en segundo plano el cacheo de cualquier portada que aún no
   *  lo tenga — no bloquea el render, cada una se sustituye sola al
   *  terminar (ver `cachedCovers`). */
  private cacheCovers(): void {
    for (const series of this.library.library()) {
      if (!series.cover || this.cachedCovers()[series.id]) continue;
      void this.library.cacheCoverSrc(series.cover).then((cached) => {
        if (!cached) return;
        this.cachedCovers.update((map) => ({ ...map, [series.id]: cached }));
      });
    }
  }

  setFilter(filter: Filter): void {
    this.filter.set(filter);
    this.filterMenuOpen.set(false);
    this.page.set(0);
  }

  setSearch(value: string): void {
    this.search.set(value);
    this.page.set(0);
  }

  toggleFilterMenu(event: Event): void {
    event.stopPropagation();
    this.filterMenuOpen.update((open) => !open);
  }

  @HostListener('document:click')
  closeFilterMenu(): void {
    this.filterMenuOpen.set(false);
  }

  goToPage(delta: number): void {
    this.page.update((p) => Math.min(Math.max(p + delta, 0), this.totalPages() - 1));
  }

  async rescan(): Promise<void> {
    if (this.rescanning()) return;
    this.rescanning.set(true);
    this.rescanMsg.set(null);
    try {
      const { newTitles, newSeries } = await this.library.quickRescan();
      this.cacheCovers();
      this.rescanMsg.set(
        newTitles === 0
          ? 'No hay tomos nuevos.'
          : `${newTitles} tomo${newTitles === 1 ? '' : 's'} nuevo${newTitles === 1 ? '' : 's'}` +
              (newSeries > 0
                ? ` en ${newSeries} serie${newSeries === 1 ? '' : 's'} nueva${newSeries === 1 ? '' : 's'}`
                : '') +
              '.',
      );
    } catch (err) {
      this.rescanMsg.set(`Error al reescanear: ${String(err)}`);
    } finally {
      this.rescanning.set(false);
      setTimeout(() => this.rescanMsg.set(null), 4000);
    }
  }

  async openSeries(seriesId: string): Promise<void> {
    const series = this.library.library().find((s) => s.id === seriesId);
    if (!series) return;
    const titleId = continueReadingTitleId(series);
    if (!titleId) return;
    await this.router.navigate(['/read', titleId]);
  }
}
