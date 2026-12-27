import {
  Component,
  ElementRef,
  HostListener,
  OnInit,
  ViewChild,
  computed,
  inject,
  signal,
} from '@angular/core';
import { ActivatedRoute, Router, RouterLink } from '@angular/router';
import {
  LucideCamera,
  LucideChevronLeft,
  LucideChevronRight,
  LucideChevronsLeft,
  LucideChevronsRight,
  LucideHome,
  LucideRotateCcw,
  LucideSearch,
  LucideZoomIn,
  LucideZoomOut,
} from '@lucide/angular';
import { convertFileSrc } from '@tauri-apps/api/core';
import * as pdfjsLib from 'pdfjs-dist';
import type { PDFDocumentProxy } from 'pdfjs-dist';
import { LibraryService } from '../../library';
import { TitleDto } from '../../library.types';
import { TooltipDirective } from '../../tooltip.directive';

// Copiado a public/ por scripts/copy-pdf-worker.mjs (postinstall) — ver
// el comentario en ese script sobre por qué no se referencia vía
// `new URL(..., import.meta.url)`.
pdfjsLib.GlobalWorkerOptions.workerSrc = 'pdf.worker.min.mjs';

const SCREENSHOTS_FOLDER_KEY = 'screenshots_folder';
const ZOOM_STEP = 0.25;
const ZOOM_MIN = 1;
const ZOOM_MAX = 3;

/** Insignia compacta de tomo para el rail (sin campo nuevo que
 *  mantener): dos letras del título + el número de tomo si se conoce.
 *  "3-Invencible20-24" o "inve25-35" → "IN" (se ignoran dígitos/signos
 *  iniciales antes de tomar las letras). */
function deriveTomoLabel(title: TitleDto): { letters: string; number: number | null } | null {
  const letters = title.display_title
    .replace(/^[^a-zA-Z]+/, '')
    .slice(0, 2)
    .toUpperCase();
  if (!letters) return null;
  return { letters, number: title.volume_number };
}

function guessImageMime(name: string): string {
  const ext = name.split('.').pop()?.toLowerCase();
  switch (ext) {
    case 'png':
      return 'image/png';
    case 'gif':
      return 'image/gif';
    case 'webp':
      return 'image/webp';
    case 'bmp':
      return 'image/bmp';
    default:
      return 'image/jpeg';
  }
}

@Component({
  selector: 'app-reader-page',
  imports: [
    RouterLink,
    LucideHome,
    LucideChevronLeft,
    LucideChevronRight,
    LucideCamera,
    LucideZoomOut,
    LucideZoomIn,
    LucideRotateCcw,
    LucideChevronsLeft,
    LucideChevronsRight,
    LucideSearch,
    TooltipDirective,
  ],
  templateUrl: './reader-page.html',
  styleUrl: './reader-page.css',
})
export class ReaderPage implements OnInit {
  private readonly route = inject(ActivatedRoute);
  private readonly router = inject(Router);
  private readonly library = inject(LibraryService);

  // Montado siempre en el template (no detrás de un @if) para que el
  // ViewChild ya exista cuando el primer render async quiera usarlo.
  @ViewChild('canvas') canvasRef?: ElementRef<HTMLCanvasElement>;
  @ViewChild('frame') frameRef?: ElementRef<HTMLDivElement>;

  protected readonly title = signal<TitleDto | null>(null);
  protected readonly currentPage = signal(1);
  protected readonly totalPages = signal(0);
  protected readonly loading = signal(true);
  protected readonly error = signal<string | null>(null);
  protected readonly imageSrc = signal<string | null>(null);

  protected readonly zoom = signal(1);
  protected readonly panX = signal(0);
  protected readonly panY = signal(0);

  protected readonly isDragging = signal(false);
  protected readonly captureMsg = signal<string | null>(null);

  protected readonly tomoLabel = computed(() => {
    const title = this.title();
    return title ? deriveTomoLabel(title) : null;
  });

  /** A partir de 4 cifras ("3000/5000") el par ya no cabe en el ancho
   *  fijo del rail en una sola línea. */
  protected readonly stackedPageRow = computed(() => this.totalPages() >= 1000);

  /** Tomo anterior/siguiente de la misma serie (por posición), o null si
   *  este ya es el primero/último — para saltar directo sin volver antes
   *  a la biblioteca. */
  private readonly siblingTitles = computed(() => {
    const title = this.title();
    if (!title) return null;
    const series = this.library.library().find((s) => s.id === title.series_id);
    if (!series) return null;
    const sorted = [...series.titles].sort((a, b) => a.position - b.position);
    const index = sorted.findIndex((t) => t.id === title.id);
    if (index === -1) return null;
    return { sorted, index };
  });

  protected readonly previousTitleId = computed(() => {
    const siblings = this.siblingTitles();
    if (!siblings || siblings.index <= 0) return null;
    return siblings.sorted[siblings.index - 1].id;
  });

  protected readonly nextTitleId = computed(() => {
    const siblings = this.siblingTitles();
    if (!siblings || siblings.index >= siblings.sorted.length - 1) return null;
    return siblings.sorted[siblings.index + 1].id;
  });

  private pdfDoc: PDFDocumentProxy | null = null;
  private pageNames: string[] = [];

  /** Descarta respuestas de `readPageBase64` que ya no sean la última
   *  petición (puede llegar fuera de orden pasando página rápido). */
  private renderRequestId = 0;

  private dragStartX = 0;
  private dragStartY = 0;
  private panStartX = 0;
  private panStartY = 0;
  private hasMoved = false;
  private pointerDownTarget: HTMLElement | null = null;

  ngOnInit(): void {
    if (this.library.library().length === 0) {
      void this.library.refresh();
    }
    // Suscrito (no snapshot): el botón "siguiente tomo" navega a
    // /read/:id sin salir de esta misma ruta, así que Angular reutiliza
    // la instancia del componente en vez de recrearla — hace falta
    // reaccionar al cambio de parámetro para recargar el título nuevo.
    this.route.paramMap.subscribe((params) => {
      const id = params.get('id');
      if (!id) {
        this.error.set('Falta el id del título');
        this.loading.set(false);
        return;
      }
      void this.loadTitle(id);
    });
  }

  private async loadTitle(id: string): Promise<void> {
    this.loading.set(true);
    this.error.set(null);
    this.pdfDoc = null;
    this.pageNames = [];
    this.imageSrc.set(null);
    this.zoom.set(1);
    this.panX.set(0);
    this.panY.set(0);

    try {
      const title = await this.library.getTitle(id);
      if (!title) {
        this.error.set('Título no encontrado');
        return;
      }

      if (title.file_format === 'pdf') {
        // Servido vía el protocolo de asset de Tauri (peticiones por rango),
        // no copiado entero a través del puente IPC — los escaneos reales
        // pueden pesar decenas o cientos de MB. El reintento es solo
        // defensivo (hiccups de red/IO reales), no un parche para un bug
        // conocido: lo que parecía una condición de carrera al navegar
        // desde el catálogo resultó ser basura de datos de prueba de e2e
        // compartiendo la SQLite de desarrollo (una serie con PDFs falsos
        // de 13 bytes) — ver bitácora, sesión del 21-12-2026.
        const url = convertFileSrc(title.file_path);
        this.pdfDoc = await this.loadPdfWithRetries(url);
        this.totalPages.set(this.pdfDoc.numPages);
      } else {
        this.pageNames = await this.library.listPages(title.file_path);
        this.totalPages.set(this.pageNames.length);
      }

      // "start": salto directo a otro tomo (botón o al cruzar el
      // límite hacia delante) — empieza por la primera página, no
      // retoma el progreso guardado. "end": cruzar el límite hacia
      // atrás entra por la última página, como pasar una hoja física.
      const openAt = this.route.snapshot.queryParamMap.get('openAt');
      const progress = await this.library.loadProgress(id);
      const startPage =
        openAt === 'end'
          ? this.totalPages()
          : openAt === 'start'
            ? 1
            : (progress?.current_page ?? 1);
      this.currentPage.set(Math.min(Math.max(startPage, 1), Math.max(this.totalPages(), 1)));
      this.title.set(title);

      await this.renderPage(title, this.currentPage());
      this.playPageTurnAnimation();
      // Deja constancia de que este es el tomo/página actual aunque no se
      // pase ninguna página: si no, un salto directo entre tomos (o cruzar
      // el límite) nunca queda en el historial de progreso y "continuar
      // leyendo" ignora por dónde se estuvo de verdad. `allowRegress:
      // false` porque `startPage` puede ser la página 1 o la última por
      // un salto de límite entre tomos, no por lectura real — no debe
      // borrar progreso de verdad ya alcanzado en este tomo.
      await this.persistProgress(false);
    } catch (err) {
      this.error.set(String(err));
    } finally {
      this.loading.set(false);
    }
  }

  @HostListener('window:keydown', ['$event'])
  onKeydown(event: KeyboardEvent): void {
    if (event.key === 'ArrowRight') {
      void this.advance(1);
    } else if (event.key === 'ArrowLeft') {
      void this.advance(-1);
    }
  }

  /** Tocar la mitad derecha de la página avanza, la izquierda retrocede
   *  (ajustado si la lectura es manga, derecha→izquierda). Resuelto aquí,
   *  no con un (click) aparte — un click nativo y este gesto competían
   *  por cambiar de página a la vez tras un arrastre. */
  private tapToAdvance(clientX: number, targetEl: HTMLElement): void {
    const rect = targetEl.getBoundingClientRect();
    const clickedRight = clientX - rect.left > rect.width / 2;
    void this.advance(clickedRight ? 1 : -1);
  }

  /** Pasar de página en el extremo del tomo cruza al tomo vecino —
   *  hacia delante entra por su primera página; hacia atrás entra por
   *  su ÚLTIMA página, como pasar una hoja física hacia atrás. */
  async advance(direction: 1 | -1): Promise<void> {
    const target = this.advanceTarget(direction);

    if (target > this.totalPages()) {
      this.goToNextTitle();
      return;
    }
    if (target < 1) {
      const id = this.previousTitleId();
      if (!id) return;
      void this.router.navigate(['/read', id], { queryParams: { openAt: 'end' } });
      return;
    }

    await this.goTo(target);
  }

  /** Si el botón de página en ese sentido no haría nada (ni cambia de
   *  página ni hay tomo vecino al que cruzar), se deshabilita. */
  protected canAdvance(direction: 1 | -1): boolean {
    const target = this.advanceTarget(direction);
    if (target >= 1 && target <= this.totalPages()) return true;
    return target > this.totalPages() ? !!this.nextTitleId() : !!this.previousTitleId();
  }

  private advanceTarget(direction: 1 | -1): number {
    const rtl = this.title()?.reading_direction === 'rtl';
    const step = rtl ? -direction : direction;
    return this.currentPage() + step;
  }

  /** Salto directo (no al pasar página en el límite): siempre empieza
   *  en la página 1, no retoma el progreso guardado de ese tomo — es
   *  "ver qué hay en el tomo de al lado", no continuar una lectura. */
  goToPreviousTitle(): void {
    const id = this.previousTitleId();
    if (!id) return;
    void this.router.navigate(['/read', id], { queryParams: { openAt: 'start' } });
  }

  goToNextTitle(): void {
    const id = this.nextTitleId();
    if (!id) return;
    void this.router.navigate(['/read', id], { queryParams: { openAt: 'start' } });
  }

  // --- Zoom + pan (rueda del ratón para zoom, arrastrar para desplazar) ---

  onWheel(event: WheelEvent): void {
    event.preventDefault();
    this.setZoom(this.zoom() - event.deltaY * 0.0015);
  }

  zoomIn(): void {
    this.setZoom(this.zoom() + ZOOM_STEP);
  }

  zoomOut(): void {
    this.setZoom(this.zoom() - ZOOM_STEP);
  }

  resetZoom(): void {
    this.setZoom(ZOOM_MIN);
  }

  private setZoom(value: number): void {
    const next = Math.min(ZOOM_MAX, Math.max(ZOOM_MIN, value));
    this.zoom.set(next);
    if (next === ZOOM_MIN) {
      this.panX.set(0);
      this.panY.set(0);
    }
  }

  // --- Gesto de arrastrar para desplazar la imagen si está ampliada ---

  onPointerDown(event: PointerEvent): void {
    this.dragStartX = event.clientX;
    this.dragStartY = event.clientY;
    this.panStartX = this.panX();
    this.panStartY = this.panY();
    this.pointerDownTarget = event.currentTarget as HTMLElement;
    this.hasMoved = false;
    this.isDragging.set(true);
  }

  onPointerMove(event: PointerEvent): void {
    if (!this.isDragging()) return;
    const dx = event.clientX - this.dragStartX;
    const dy = event.clientY - this.dragStartY;
    if (Math.abs(dx) > 6 || Math.abs(dy) > 6) this.hasMoved = true;

    if (this.zoom() > 1) {
      this.panX.set(this.panStartX + dx);
      this.panY.set(this.panStartY + dy);
    }
  }

  /** Único punto de decisión: toque simple o arrastre de zoom — nunca
   *  compite con un evento (click) aparte. */
  async onPointerUp(event: PointerEvent): Promise<void> {
    if (!this.isDragging()) return;
    this.isDragging.set(false);

    if (this.zoom() > 1) {
      return;
    }

    if (!this.hasMoved && this.pointerDownTarget) {
      this.tapToAdvance(event.clientX, this.pointerDownTarget);
    }
  }

  private async loadPdfWithRetries(url: string, attempts = 3): Promise<PDFDocumentProxy> {
    let lastError: unknown;
    for (let attempt = 1; attempt <= attempts; attempt++) {
      try {
        return await pdfjsLib.getDocument({ url }).promise;
      } catch (err) {
        lastError = err;
        await new Promise((resolve) => setTimeout(resolve, 400 * attempt));
      }
    }
    throw lastError;
  }

  onPageInputChange(value: number): void {
    if (!Number.isFinite(value)) return;
    void this.goTo(Math.round(value));
  }

  /** Teclear el número de tomo en la insignia salta directo a ese tomo de
   *  la misma serie — como los botones de tomo anterior/siguiente, entra
   *  por la página 1. */
  onTomoInputChange(value: number): void {
    if (!Number.isFinite(value)) return;
    const siblings = this.siblingTitles();
    if (!siblings) return;
    const target = siblings.sorted.find((t) => t.volume_number === Math.round(value));
    if (!target || target.id === this.title()?.id) return;
    void this.router.navigate(['/read', target.id], { queryParams: { openAt: 'start' } });
  }

  async goTo(page: number): Promise<void> {
    const title = this.title();
    if (!title) return;
    const clamped = Math.min(Math.max(page, 1), this.totalPages());
    if (clamped === this.currentPage()) return;
    this.currentPage.set(clamped);
    this.resetZoom();
    await this.renderPage(title, clamped);
    this.playPageTurnAnimation();
    // Pasar página de verdad, aunque sea hacia atrás, es una posición
    // real elegida por el usuario — a diferencia del guardado al abrir el
    // tomo, esta sí debe quedar como punto de retomada aunque sea menor
    // que la página más alta alcanzada antes.
    await this.persistProgress(true);
  }

  /** Pequeño "pop" al pasar de página — vía Web Animations API, no CSS
   *  reactivo, para no depender de que Angular recree el elemento. */
  private playPageTurnAnimation(): void {
    this.frameRef?.nativeElement.animate(
      [
        { opacity: 0.45, transform: 'scale(0.98)' },
        { opacity: 1, transform: 'scale(1)' },
      ],
      { duration: 180, easing: 'ease-out' },
    );
  }

  async next(): Promise<void> {
    await this.goTo(this.currentPage() + 1);
  }

  async previous(): Promise<void> {
    await this.goTo(this.currentPage() - 1);
  }

  private async renderPage(title: TitleDto, page: number): Promise<void> {
    const requestId = ++this.renderRequestId;
    if (title.file_format === 'pdf') {
      await this.renderPdfPage(page, requestId);
    } else {
      await this.renderArchivePage(title.file_path, page, requestId);
    }
  }

  /** Pasar de página varias veces rápido sin esperar a que termine la
   *  anterior lanzaba dos `render()` de PDF.js a la vez sobre el MISMO
   *  canvas (que además se redimensiona justo antes) — de ahí el frame
   *  en negro o a medias según la velocidad. `RenderTask.cancel()` solo
   *  INICIA la cancelación (probado: incluso esperando su promesa
   *  rechazada antes de re-render, PDF.js seguía quejándose de "same
   *  canvas during multiple render() operations"), así que en vez de
   *  pelear con ese timing se encola cada render detrás del anterior:
   *  nunca hay dos `render()` a la vez sobre el mismo canvas. */
  private pdfRenderQueue: Promise<void> = Promise.resolve();

  private renderPdfPage(page: number, requestId: number): Promise<void> {
    const run = this.pdfRenderQueue.then(() => this.renderPdfPageNow(page, requestId));
    // Solo para no romper la cadena de la cola si este render falla — el
    // error real lo sigue propagando `run`, que es lo que se devuelve.
    this.pdfRenderQueue = run.catch(() => undefined);
    return run;
  }

  /** `requestId` descarta un render que quedó esperando en la cola si,
   *  mientras tanto, se cruzó a otro tomo (otro `pdfDoc`) — si no, un
   *  render tardío del tomo anterior podía pintarse encima del tomo
   *  nuevo ya cargado (comprobado en la cola: solo evita que dos
   *  `render()` compitan por el MISMO documento, no que uno de un
   *  documento ya reemplazado se cuele después). */
  private async renderPdfPageNow(page: number, requestId: number): Promise<void> {
    if (!this.pdfDoc || !this.canvasRef || requestId !== this.renderRequestId) return;
    const pdfPage = await this.pdfDoc.getPage(page);
    if (requestId !== this.renderRequestId) return;
    const viewport = pdfPage.getViewport({ scale: 1.5 });
    const canvas = this.canvasRef.nativeElement;
    const context = canvas.getContext('2d');
    if (!context) return;
    canvas.width = viewport.width;
    canvas.height = viewport.height;
    await pdfPage.render({ canvasContext: context, viewport }).promise;
  }

  /** La respuesta de `readPageBase64` puede llegar fuera de orden si se
   *  pide página tras página sin esperar — solo se aplica si sigue
   *  siendo la petición más reciente. */
  private async renderArchivePage(
    filePath: string,
    page: number,
    requestId: number,
  ): Promise<void> {
    const pageName = this.pageNames[page - 1];
    if (!pageName) return;
    const base64 = await this.library.readPageBase64(filePath, pageName);
    if (requestId !== this.renderRequestId) return;
    this.imageSrc.set(`data:${guessImageMime(pageName)};base64,${base64}`);
  }

  private async persistProgress(allowRegress: boolean): Promise<void> {
    const title = this.title();
    if (!title) return;
    await this.library.saveProgress(
      {
        title_id: title.id,
        current_page: this.currentPage(),
        total_pages: this.totalPages(),
      },
      allowRegress,
    );
  }

  // --- Capturar la página actual como imagen ---

  async captureCurrentPage(): Promise<void> {
    const title = this.title();
    if (!title) return;

    const folder = await this.library.getSetting(SCREENSHOTS_FOLDER_KEY);
    if (!folder) {
      this.flashCaptureMsg('Configura una carpeta de capturas en Ajustes');
      return;
    }

    let base64: string | null = null;
    if (title.file_format === 'pdf' && this.canvasRef) {
      base64 = this.canvasRef.nativeElement.toDataURL('image/png').split(',')[1] ?? null;
    } else if (this.imageSrc()) {
      base64 = this.imageSrc()!.split(',')[1] ?? null;
    }
    if (!base64) {
      this.flashCaptureMsg('No se pudo capturar la página');
      return;
    }

    const fileName = `${title.display_title}-p${this.currentPage()}.png`;
    try {
      const path = await this.library.saveScreenshot(folder, title.series_id, fileName, base64);
      this.flashCaptureMsg(`Guardado: ${path}`);
    } catch (err) {
      this.flashCaptureMsg(`Error al guardar: ${String(err)}`);
    }
  }

  private flashCaptureMsg(msg: string): void {
    this.captureMsg.set(msg);
    setTimeout(() => this.captureMsg.set(null), 2500);
  }
}
