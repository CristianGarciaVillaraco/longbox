import { Component, OnInit, computed, inject, signal } from '@angular/core';
import { Router, RouterLink } from '@angular/router';
import { convertFileSrc } from '@tauri-apps/api/core';
import {
  LucideArrowLeft,
  LucideArrowRight,
  LucideChevronDown,
  LucideChevronUp,
} from '@lucide/angular';
import { LibraryService } from '../../library';
import { ReadingDirection, SeriesDto, TitleDto } from '../../library.types';
import { MergedTitle, mergeScannedTitles } from '../../series-progress';

type DraftTitle = MergedTitle;

interface DraftGroup {
  name: string;
  titles: DraftTitle[];
}

interface DraftPage {
  file_name: string;
  position: number;
}

/** Nombre de carpeta por defecto para el PDF de un tomo de fotos — mismo
 *  nombre que ya tenía la carpeta soltada, igual que hacía el antiguo
 *  empaquetado automático. */
function folderBaseName(folder: string): string {
  return folder.split(/[/\\]/).pop() || 'Tomo 1';
}

function toDrafts(
  seriesList: SeriesDto[],
  existingSeriesById: Map<string, SeriesDto>,
  existingTitleById: Map<string, TitleDto>,
): DraftTitle[] {
  return mergeScannedTitles(seriesList, existingSeriesById, existingTitleById);
}

@Component({
  selector: 'app-add-library-page',
  imports: [RouterLink, LucideArrowLeft, LucideArrowRight, LucideChevronUp, LucideChevronDown],
  templateUrl: './add-library-page.html',
  styleUrl: './add-library-page.css',
})
export class AddLibraryPage implements OnInit {
  private readonly library = inject(LibraryService);
  private readonly router = inject(Router);

  protected readonly drafts = signal<DraftTitle[]>([]);
  // `Partial<...>` porque de verdad puede faltar la clave (no toda
  // serie tiene portada puesta) — con `Record<string, string>` a secas
  // el compilador tipaba el acceso por índice como `string` siempre,
  // así que el `?? ''` del template se marcaba como código muerto (NG8102)
  // cuando en runtime sí hacía falta.
  protected readonly covers = signal<Partial<Record<string, string>>>({});
  protected readonly scanning = signal(false);
  protected readonly saving = signal(false);
  protected readonly error = signal<string | null>(null);
  protected readonly scanned = signal(false);
  /** Las series nuevas se revisan de una en una (en vez de todas
   *  apiladas en una sola pantalla larga) — menos abrumador con varias
   *  series nuevas a la vez. */
  protected readonly groupIndex = signal(0);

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
        titles: [...titles].sort((a, b) => a.position - b.position),
      }));
  });

  protected readonly currentGroup = computed<DraftGroup | null>(
    () => this.groups()[this.groupIndex()] ?? null,
  );

  protected readonly isLastGroup = computed(() => this.groupIndex() >= this.groups().length - 1);

  /** Carpetas de fotos sueltas detectadas en la importación, pendientes
   *  de revisar una a una ANTES de caer en el escaneo/confirmación de
   *  series de siempre — ver `LibraryService.pendingImageGroups`. */
  protected readonly imageFolders = signal<string[]>([]);
  protected readonly imageFolderIndex = signal(0);
  protected readonly imagePages = signal<DraftPage[]>([]);
  protected readonly imageGroupName = signal('');
  protected readonly imageScanning = signal(false);
  protected readonly buildingImages = signal(false);

  protected readonly currentImageFolder = computed<string | null>(
    () => this.imageFolders()[this.imageFolderIndex()] ?? null,
  );
  protected readonly isLastImageFolder = computed(
    () => this.imageFolderIndex() >= this.imageFolders().length - 1,
  );
  protected readonly sortedImagePages = computed<DraftPage[]>(() =>
    [...this.imagePages()].sort((a, b) => a.position - b.position),
  );

  async ngOnInit(): Promise<void> {
    const imageFolders = this.library.pendingImageGroups();
    if (imageFolders.length > 0) {
      this.library.pendingImageGroups.set([]);
      this.imageFolders.set(imageFolders);
      await this.loadImageFolder(imageFolders[0]);
      return;
    }
    await this.continueAfterImageReview();
  }

  private async continueAfterImageReview(): Promise<void> {
    const pendingPath = this.library.pendingImportPath();
    if (pendingPath) {
      this.library.pendingImportPath.set(null);
      await this.scan(pendingPath);
    }
  }

  private async loadImageFolder(folder: string): Promise<void> {
    this.imageScanning.set(true);
    this.error.set(null);
    try {
      const files = await this.library.scanImageFolder(folder);
      this.imagePages.set(files.map((file_name, index) => ({ file_name, position: index })));
      this.imageGroupName.set(folderBaseName(folder));
    } catch (err) {
      this.error.set(String(err));
    } finally {
      this.imageScanning.set(false);
    }
  }

  /** URL utilizable en `<img>` para una página de fotos todavía sin
   *  empaquetar, a partir de la carpeta que se está revisando. */
  imageSrc(fileName: string): string {
    const folder = this.currentImageFolder();
    if (!folder) return '';
    return convertFileSrc(`${folder}/${fileName}`);
  }

  renameImageGroup(name: string): void {
    this.imageGroupName.set(name.trim() || this.imageGroupName());
  }

  moveImagePageUp(index: number): void {
    this.swapImagePositions(index, index - 1);
  }

  moveImagePageDown(index: number): void {
    this.swapImagePositions(index, index + 1);
  }

  private swapImagePositions(a: number, b: number): void {
    const pages = this.sortedImagePages();
    if (a < 0 || b < 0 || a >= pages.length || b >= pages.length) return;
    const fileA = pages[a].file_name;
    const fileB = pages[b].file_name;
    const posA = pages[a].position;
    const posB = pages[b].position;
    this.imagePages.update((all) =>
      all.map((p) => {
        if (p.file_name === fileA) return { ...p, position: posB };
        if (p.file_name === fileB) return { ...p, position: posA };
        return p;
      }),
    );
  }

  /** Construye el PDF de este tomo de fotos (borrando las imágenes
   *  originales) y pasa a la siguiente carpeta pendiente, o al escaneo
   *  final si ya era la última. */
  async confirmImagePages(): Promise<void> {
    const folder = this.currentImageFolder();
    if (!folder) return;
    this.buildingImages.set(true);
    this.error.set(null);
    try {
      const files = this.sortedImagePages().map((p) => p.file_name);
      await this.library.buildPdfsFromImages(
        folder,
        [{ name: this.imageGroupName(), files }],
        false,
        true,
      );
      if (this.isLastImageFolder()) {
        this.imageFolders.set([]);
        await this.continueAfterImageReview();
      } else {
        const next = this.imageFolderIndex() + 1;
        this.imageFolderIndex.set(next);
        await this.loadImageFolder(this.imageFolders()[next]);
      }
    } catch (err) {
      this.error.set(String(err));
    } finally {
      this.buildingImages.set(false);
    }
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
        this.library.library().flatMap((s) => s.titles.map((t) => [t.id, t] as const)),
      );

      const result = await this.library.scan(rootPath);
      const merged = toDrafts(result, existingSeriesById, existingTitleById);
      // Esta pantalla es para revisar/confirmar lo NUEVO, no para
      // volver a listar tomos que ya están guardados tal cual (un
      // reescaneo de una carpeta grande podía enterrar lo nuevo entre
      // cientos de tomos ya conocidos).
      this.drafts.set(merged.filter((d) => !existingTitleById.has(d.id)));
      this.covers.set({});
      this.groupIndex.set(0);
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
      all.map((d) => (d.series_name === oldName ? { ...d, series_name: trimmed } : d)),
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
      all.map((d) => (d.id === titleId ? { ...d, series_name: trimmed } : d)),
    );
  }

  setDisplayTitle(titleId: string, value: string): void {
    this.drafts.update((all) =>
      all.map((d) => (d.id === titleId ? { ...d, display_title: value } : d)),
    );
  }

  setReadingDirection(titleId: string, value: ReadingDirection): void {
    this.drafts.update((all) =>
      all.map((d) => (d.id === titleId ? { ...d, reading_direction: value } : d)),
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
      }),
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

  goToPreviousGroup(): void {
    this.groupIndex.update((i) => Math.max(0, i - 1));
  }

  /** En la última serie, "siguiente" ya es confirmar y guardar todo de
   *  golpe (una sola llamada al final, no una por serie). */
  async goToNextGroup(): Promise<void> {
    if (this.isLastGroup()) {
      await this.confirmAndSave();
      return;
    }
    this.groupIndex.update((i) => i + 1);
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
          position: titleIndex,
        })),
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
