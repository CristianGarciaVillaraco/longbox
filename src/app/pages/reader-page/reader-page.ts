import { Component, ElementRef, HostListener, OnInit, ViewChild, inject, signal } from '@angular/core';
import { ActivatedRoute, RouterLink } from '@angular/router';
import {
  LucideCamera,
  LucideChevronLeft,
  LucideChevronRight,
  LucideHome,
  LucideZoomOut
} from '@lucide/angular';
import { convertFileSrc } from '@tauri-apps/api/core';
import * as pdfjsLib from 'pdfjs-dist';
import type { PDFDocumentProxy } from 'pdfjs-dist';
import { LibraryService } from '../../library';
import { TitleDto } from '../../library.types';

// Copiado a public/ por scripts/copy-pdf-worker.mjs (postinstall) — ver
// el comentario en ese script sobre por qué no se referencia vía
// `new URL(..., import.meta.url)`.
pdfjsLib.GlobalWorkerOptions.workerSrc = 'pdf.worker.min.mjs';

const PAGE_TURN_ANIMATION_KEY = 'page_turn_animation';
const SCREENSHOTS_FOLDER_KEY = 'screenshots_folder';
const DRAG_COMMIT_THRESHOLD_DEG = 28;
const DRAG_MAX_DEG = 55;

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
  imports: [RouterLink, LucideHome, LucideChevronLeft, LucideChevronRight, LucideCamera, LucideZoomOut],
  templateUrl: './reader-page.html',
  styleUrl: './reader-page.css'
})
export class ReaderPage implements OnInit {
  private readonly route = inject(ActivatedRoute);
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

  protected readonly animationEnabled = signal(false);
  protected readonly dragAngle = signal(0);
  protected readonly isDragging = signal(false);
  protected readonly captureMsg = signal<string | null>(null);

  private pdfDoc: PDFDocumentProxy | null = null;
  private pageNames: string[] = [];

  private dragStartX = 0;
  private dragStartY = 0;
  private panStartX = 0;
  private panStartY = 0;
  private hasMoved = false;
  private pointerDownTarget: HTMLElement | null = null;

  async ngOnInit(): Promise<void> {
    const id = this.route.snapshot.paramMap.get('id');
    if (!id) {
      this.error.set('Falta el id del título');
      this.loading.set(false);
      return;
    }

    this.animationEnabled.set((await this.library.getSetting(PAGE_TURN_ANIMATION_KEY)) === 'on');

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

      const progress = await this.library.loadProgress(id);
      const startPage = progress?.current_page ?? 1;
      this.currentPage.set(Math.min(Math.max(startPage, 1), Math.max(this.totalPages(), 1)));
      this.title.set(title);

      await this.renderPage(title, this.currentPage());
      this.playPageTurnAnimation();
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

  async advance(direction: 1 | -1): Promise<void> {
    const rtl = this.title()?.reading_direction === 'rtl';
    const step = rtl ? -direction : direction;
    await this.goTo(this.currentPage() + step);
  }

  // --- Zoom + pan (rueda del ratón para zoom, arrastrar para desplazar) ---

  onWheel(event: WheelEvent): void {
    event.preventDefault();
    const next = Math.min(3, Math.max(1, this.zoom() - event.deltaY * 0.0015));
    this.zoom.set(next);
    if (next === 1) {
      this.panX.set(0);
      this.panY.set(0);
    }
  }

  resetZoom(): void {
    this.zoom.set(1);
    this.panX.set(0);
    this.panY.set(0);
  }

  // --- Gesto de arrastrar para doblar la página (si está activado) o
  //     para desplazar la imagen si está ampliada ---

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
      return;
    }

    if (!this.animationEnabled()) return;

    // El ancho de referencia es el de la página renderizada, no el del
    // contenedor (que ocupa toda la ventana) — si no, el gesto necesita
    // arrastrar cientos de píxeles de más para notarse.
    const width = this.frameRef?.nativeElement.clientWidth || 300;
    const progress = Math.max(-1, Math.min(1, dx / (width * 0.6)));
    this.dragAngle.set(progress * DRAG_MAX_DEG);
  }

  /** Único punto de decisión: toque simple, arrastre de zoom, o doblado de
   *  página — nunca compite con un evento (click) aparte. */
  async onPointerUp(event: PointerEvent): Promise<void> {
    if (!this.isDragging()) return;
    this.isDragging.set(false);

    if (this.zoom() > 1) {
      return;
    }

    const angle = this.dragAngle();
    this.dragAngle.set(0);

    if (this.animationEnabled() && Math.abs(angle) > DRAG_COMMIT_THRESHOLD_DEG) {
      const direction = angle < 0 ? 1 : -1;
      await this.commitDragTurn(direction);
      return;
    }

    if (!this.hasMoved && this.pointerDownTarget) {
      this.tapToAdvance(event.clientX, this.pointerDownTarget);
    }
  }

  private async commitDragTurn(direction: 1 | -1): Promise<void> {
    const title = this.title();
    if (!title) return;
    const rtl = title.reading_direction === 'rtl';
    const step = rtl ? -direction : direction;
    const clamped = Math.min(Math.max(this.currentPage() + step, 1), this.totalPages());
    if (clamped === this.currentPage()) return;

    this.currentPage.set(clamped);
    await this.renderPage(title, clamped);
    this.playFlipSettleAnimation(direction);
    await this.persistProgress();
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

  async goTo(page: number): Promise<void> {
    const title = this.title();
    if (!title) return;
    const clamped = Math.min(Math.max(page, 1), this.totalPages());
    if (clamped === this.currentPage()) return;
    this.currentPage.set(clamped);
    await this.renderPage(title, clamped);
    this.playPageTurnAnimation();
    await this.persistProgress();
  }

  /** Pequeño "pop" al pasar de página — vía Web Animations API, no CSS
   *  reactivo, para no depender de que Angular recree el elemento. */
  private playPageTurnAnimation(): void {
    this.frameRef?.nativeElement.animate(
      [
        { opacity: 0.45, transform: 'scale(0.98)' },
        { opacity: 1, transform: 'scale(1)' }
      ],
      { duration: 180, easing: 'ease-out' }
    );
  }

  /** La página nueva "entra" girando desde el lado contrario al que se
   *  arrastró, hasta asentarse — el remate del gesto de doblar página. */
  private playFlipSettleAnimation(direction: 1 | -1): void {
    const fromDeg = direction === 1 ? 70 : -70;
    this.frameRef?.nativeElement.animate(
      [
        { transform: `rotateY(${fromDeg}deg)`, opacity: 0.3 },
        { transform: 'rotateY(0deg)', opacity: 1 }
      ],
      { duration: 220, easing: 'ease-out' }
    );
  }

  async next(): Promise<void> {
    await this.goTo(this.currentPage() + 1);
  }

  async previous(): Promise<void> {
    await this.goTo(this.currentPage() - 1);
  }

  private async renderPage(title: TitleDto, page: number): Promise<void> {
    if (title.file_format === 'pdf') {
      await this.renderPdfPage(page);
    } else {
      await this.renderArchivePage(title.file_path, page);
    }
  }

  private async renderPdfPage(page: number): Promise<void> {
    if (!this.pdfDoc || !this.canvasRef) return;
    const pdfPage = await this.pdfDoc.getPage(page);
    const viewport = pdfPage.getViewport({ scale: 1.5 });
    const canvas = this.canvasRef.nativeElement;
    const context = canvas.getContext('2d');
    if (!context) return;
    canvas.width = viewport.width;
    canvas.height = viewport.height;
    await pdfPage.render({ canvasContext: context, viewport }).promise;
  }

  private async renderArchivePage(filePath: string, page: number): Promise<void> {
    const pageName = this.pageNames[page - 1];
    if (!pageName) return;
    const base64 = await this.library.readPageBase64(filePath, pageName);
    this.imageSrc.set(`data:${guessImageMime(pageName)};base64,${base64}`);
  }

  private async persistProgress(): Promise<void> {
    const title = this.title();
    if (!title) return;
    await this.library.saveProgress({
      title_id: title.id,
      current_page: this.currentPage(),
      total_pages: this.totalPages()
    });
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
