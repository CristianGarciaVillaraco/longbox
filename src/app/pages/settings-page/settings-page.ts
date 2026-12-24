import { Component, OnInit, inject, signal } from '@angular/core';
import { RouterLink } from '@angular/router';
import { getName, getVersion } from '@tauri-apps/api/app';
import { LucideArrowLeft, LucideFolderOpen } from '@lucide/angular';
import { LibraryService } from '../../library';
import { AddLibraryPage } from '../add-library-page/add-library-page';
import { PdfCreatorPage } from '../pdf-creator-page/pdf-creator-page';

const SCREENSHOTS_FOLDER_KEY = 'screenshots_folder';
const APP_AUTHOR = 'Cristian Garcia Villaraco Aguilar';

@Component({
  selector: 'app-settings-page',
  imports: [RouterLink, LucideArrowLeft, LucideFolderOpen, AddLibraryPage, PdfCreatorPage],
  templateUrl: './settings-page.html',
  styleUrl: './settings-page.css',
})
export class SettingsPage implements OnInit {
  private readonly library = inject(LibraryService);

  protected readonly screenshotsFolder = signal('');
  protected readonly saved = signal(false);

  protected readonly appName = signal('');
  protected readonly appVersion = signal('');
  protected readonly appAuthor = APP_AUTHOR;

  async ngOnInit(): Promise<void> {
    this.screenshotsFolder.set((await this.library.getSetting(SCREENSHOTS_FOLDER_KEY)) ?? '');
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

  private flashSaved(): void {
    this.saved.set(true);
    setTimeout(() => this.saved.set(false), 1500);
  }
}
