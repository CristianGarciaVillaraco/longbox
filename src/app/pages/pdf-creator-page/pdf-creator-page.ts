import { Component, computed, inject, signal } from '@angular/core';
import { RouterLink } from '@angular/router';
import { LucideArrowLeft, LucideChevronDown, LucideChevronUp } from '@lucide/angular';
import { LibraryService } from '../../library';

interface DraftPage {
  file_name: string;
  group_name: string;
  position: number;
}

interface DraftPageGroup {
  name: string;
  pages: DraftPage[];
}

@Component({
  selector: 'app-pdf-creator-page',
  imports: [RouterLink, LucideArrowLeft, LucideChevronUp, LucideChevronDown],
  templateUrl: './pdf-creator-page.html',
  styleUrl: './pdf-creator-page.css',
})
export class PdfCreatorPage {
  private readonly library = inject(LibraryService);

  protected readonly folder = signal('');
  protected readonly drafts = signal<DraftPage[]>([]);
  protected readonly scanning = signal(false);
  protected readonly creating = signal(false);
  protected readonly scanned = signal(false);
  protected readonly error = signal<string | null>(null);
  protected readonly createdPaths = signal<string[] | null>(null);

  /** Orden de aparición de cada tomo = el de su primera página en la
   *  carpeta, no alfabético — tiene más sentido para tomos secuenciales
   *  que para series independientes (a diferencia de Añadir biblioteca). */
  protected readonly groups = computed<DraftPageGroup[]>(() => {
    const byName = new Map<string, DraftPage[]>();
    for (const draft of this.drafts()) {
      const list = byName.get(draft.group_name) ?? [];
      list.push(draft);
      byName.set(draft.group_name, list);
    }
    return [...byName.entries()].map(([name, pages]) => ({
      name,
      pages: [...pages].sort((a, b) => a.position - b.position),
    }));
  });

  async pickFolder(): Promise<void> {
    const path = await this.library.pickFolder();
    if (!path) return;
    this.folder.set(path);
    this.scanned.set(false);
    this.createdPaths.set(null);
  }

  async scan(): Promise<void> {
    const folder = this.folder();
    if (!folder) return;
    this.scanning.set(true);
    this.error.set(null);
    try {
      const files = await this.library.scanImageFolder(folder);
      this.drafts.set(
        files.map((file_name, index) => ({ file_name, group_name: 'Tomo 1', position: index })),
      );
      this.scanned.set(true);
    } catch (err) {
      this.error.set(String(err));
    } finally {
      this.scanning.set(false);
    }
  }

  renameGroup(oldName: string, newName: string): void {
    const trimmed = newName.trim();
    if (!trimmed || trimmed === oldName) return;
    this.drafts.update((all) =>
      all.map((d) => (d.group_name === oldName ? { ...d, group_name: trimmed } : d)),
    );
  }

  moveToGroup(fileName: string, newGroupName: string): void {
    const trimmed = newGroupName.trim();
    if (!trimmed) return;
    this.drafts.update((all) =>
      all.map((d) => (d.file_name === fileName ? { ...d, group_name: trimmed } : d)),
    );
  }

  moveUp(group: DraftPageGroup, index: number): void {
    this.swapPositions(group, index, index - 1);
  }

  moveDown(group: DraftPageGroup, index: number): void {
    this.swapPositions(group, index, index + 1);
  }

  private swapPositions(group: DraftPageGroup, a: number, b: number): void {
    if (a < 0 || b < 0 || a >= group.pages.length || b >= group.pages.length) return;
    const fileA = group.pages[a].file_name;
    const fileB = group.pages[b].file_name;
    const posA = group.pages[a].position;
    const posB = group.pages[b].position;
    this.drafts.update((all) =>
      all.map((d) => {
        if (d.file_name === fileA) return { ...d, position: posB };
        if (d.file_name === fileB) return { ...d, position: posA };
        return d;
      }),
    );
  }

  async confirmAndCreate(): Promise<void> {
    this.creating.set(true);
    this.error.set(null);
    try {
      const groups = this.groups().map((g) => ({
        name: g.name,
        files: g.pages.map((p) => p.file_name),
      }));
      const paths = await this.library.buildPdfsFromImages(this.folder(), groups, true, false);
      this.createdPaths.set(paths);
      this.scanned.set(false);
      this.drafts.set([]);
    } catch (err) {
      this.error.set(String(err));
    } finally {
      this.creating.set(false);
    }
  }
}
