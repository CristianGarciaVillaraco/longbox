import { Component, OnInit, inject, signal } from '@angular/core';
import { Router, RouterLink } from '@angular/router';
import { getName, getVersion } from '@tauri-apps/api/app';
import { revealItemInDir } from '@tauri-apps/plugin-opener';
import {
  LucideArrowLeft,
  LucideArrowRight,
  LucideFolderInput,
  LucideFolderOpen,
  LucideFolderSymlink,
  LucidePlus,
  LucideX,
} from '@lucide/angular';
import { LibraryService } from '../../library';

const SCREENSHOTS_FOLDER_KEY = 'screenshots_folder';
const APP_AUTHOR = 'Cristian Garcia Villaraco Aguilar';

@Component({
  selector: 'app-settings-page',
  imports: [
    RouterLink,
    LucideArrowLeft,
    LucideArrowRight,
    LucideFolderInput,
    LucideFolderOpen,
    LucideFolderSymlink,
    LucidePlus,
    LucideX,
  ],
  templateUrl: './settings-page.html',
  styleUrl: './settings-page.css',
})
export class SettingsPage implements OnInit {
  private readonly library = inject(LibraryService);
  private readonly router = inject(Router);

  protected readonly screenshotsFolder = signal('');
  protected readonly saved = signal(false);
  protected readonly roots = signal<string[]>([]);

  protected readonly appName = signal('');
  protected readonly appVersion = signal('');
  protected readonly appAuthor = APP_AUTHOR;

  protected readonly exportingBackup = signal(false);
  protected readonly importingBackup = signal(false);
  protected readonly backupMessage = signal<string | null>(null);
  protected readonly backupError = signal<string | null>(null);

  protected readonly remappingRoot = signal<string | null>(null);
  protected readonly remapMessage = signal<string | null>(null);
  protected readonly remapError = signal<string | null>(null);

  async ngOnInit(): Promise<void> {
    this.screenshotsFolder.set((await this.library.getSetting(SCREENSHOTS_FOLDER_KEY)) ?? '');
    this.roots.set(await this.library.loadRoots());
    // Vía la API de Tauri (lee tauri.conf.json en tiempo real), no a mano,
    // para que nunca se desactualice si cambia el nombre/version del paquete.
    const [name, version] = await Promise.all([getName(), getVersion()]);
    this.appName.set(name);
    this.appVersion.set(version);
  }

  async pickScreenshotsFolder(): Promise<void> {
    const path = await this.library.pickFolder();
    if (!path) return;
    this.screenshotsFolder.set(path);
    await this.library.setSetting(SCREENSHOTS_FOLDER_KEY, path);
    this.flashSaved();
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

  /** La carpeta se movió/renombró en disco: reescribe la base de datos
   *  para que series/tomos/progreso sigan la ruta nueva en vez de
   *  perderse en el próximo escaneo. */
  async remapRootClick(oldRoot: string): Promise<void> {
    const newRoot = await this.library.pickFolder();
    if (!newRoot) return;
    this.remappingRoot.set(oldRoot);
    this.remapError.set(null);
    this.remapMessage.set(null);
    try {
      const summary = await this.library.remapRoot(oldRoot, newRoot);
      this.remapMessage.set(`Ruta actualizada: ${summary.series} series, ${summary.titles} tomos`);
      this.roots.set(await this.library.loadRoots());
      await this.library.refresh();
    } catch (err) {
      this.remapError.set(String(err));
    } finally {
      this.remappingRoot.set(null);
    }
  }

  /** Escanear una raíz es el mismo flujo de confirmación que el import por
   *  arrastrar y soltar — se reutiliza `pendingImportPath` para llevar al
   *  usuario a su propia pantalla en vez de hacerlo aquí mismo. */
  async scanRoot(path: string): Promise<void> {
    this.library.pendingImportPath.set(path);
    await this.router.navigateByUrl('/import');
  }

  /** `openPath` exige permiso/scope adicional (`opener:allow-open-path`)
   *  para rutas arbitrarias fuera del scope de fs — `revealItemInDir` no
   *  hace ninguna comprobación de scope y ya viene en `opener:default`,
   *  además selecciona la carpeta en su padre en vez de abrirla a ciegas. */
  async openRootFolder(path: string): Promise<void> {
    await revealItemInDir(path);
  }

  async exportLibraryClick(): Promise<void> {
    this.exportingBackup.set(true);
    this.backupError.set(null);
    this.backupMessage.set(null);
    try {
      const path = await this.library.exportLibrary();
      if (path) this.backupMessage.set(`Copia de seguridad guardada en ${path}`);
    } catch (err) {
      this.backupError.set(String(err));
    } finally {
      this.exportingBackup.set(false);
    }
  }

  async importLibraryClick(): Promise<void> {
    this.importingBackup.set(true);
    this.backupError.set(null);
    this.backupMessage.set(null);
    try {
      const summary = await this.library.importLibrary();
      if (summary) {
        this.backupMessage.set(
          `Restaurado: ${summary.series} series, ${summary.titles} tomos, ${summary.roots} carpetas raíz`,
        );
        this.roots.set(await this.library.loadRoots());
        await this.library.refresh();
      }
    } catch (err) {
      this.backupError.set(String(err));
    } finally {
      this.importingBackup.set(false);
    }
  }

  private flashSaved(): void {
    this.saved.set(true);
    setTimeout(() => this.saved.set(false), 1500);
  }
}
