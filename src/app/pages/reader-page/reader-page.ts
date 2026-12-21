import { Component, ElementRef, HostListener, OnInit, ViewChild, inject, signal } from '@angular/core';
import { ActivatedRoute, RouterLink } from '@angular/router';
import { LucideChevronLeft, LucideChevronRight, LucideHome } from '@lucide/angular';
import { convertFileSrc } from '@tauri-apps/api/core';
import * as pdfjsLib from 'pdfjs-dist';
import type { PDFDocumentProxy } from 'pdfjs-dist';
import { LibraryService } from '../../library';
import { TitleDto } from '../../library.types';

// Copiado a public/ por scripts/copy-pdf-worker.mjs (postinstall) — ver
// el comentario en ese script sobre por qué no se referencia vía
// `new URL(..., import.meta.url)`.
pdfjsLib.GlobalWorkerOptions.workerSrc = 'pdf.worker.min.mjs';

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
  imports: [RouterLink, LucideHome, LucideChevronLeft, LucideChevronRight],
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

  private pdfDoc: PDFDocumentProxy | null = null;
  private pageNames: string[] = [];

  async ngOnInit(): Promise<void> {
    const id = this.route.snapshot.paramMap.get('id');
    if (!id) {
      this.error.set('Falta el id del título');
      this.loading.set(false);
      return;
    }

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

  /** Click en la mitad derecha de la página avanza, en la izquierda retrocede
   *  (ajustado si la lectura es manga, derecha→izquierda). */
  onPageClick(event: MouseEvent): void {
    const target = event.currentTarget as HTMLElement;
    const rect = target.getBoundingClientRect();
    const clickedRight = event.clientX - rect.left > rect.width / 2;
    void this.advance(clickedRight ? 1 : -1);
  }

  async advance(direction: 1 | -1): Promise<void> {
    const rtl = this.title()?.reading_direction === 'rtl';
    const step = rtl ? -direction : direction;
    await this.goTo(this.currentPage() + step);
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
}
