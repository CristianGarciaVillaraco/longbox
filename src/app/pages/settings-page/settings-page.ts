import { Component, OnInit, inject, signal } from '@angular/core';
import { RouterLink } from '@angular/router';
import { LucideArrowLeft, LucideFolderOpen } from '@lucide/angular';
import { LibraryService } from '../../library';
import { AddLibraryPage } from '../add-library-page/add-library-page';
import { PdfCreatorPage } from '../pdf-creator-page/pdf-creator-page';

const SCREENSHOTS_FOLDER_KEY = 'screenshots_folder';

@Component({
  selector: 'app-settings-page',
  imports: [RouterLink, LucideArrowLeft, LucideFolderOpen, AddLibraryPage, PdfCreatorPage],
  templateUrl: './settings-page.html',
  styleUrl: './settings-page.css'
})
export class SettingsPage implements OnInit {
  private readonly library = inject(LibraryService);

  protected readonly screenshotsFolder = signal('');
  protected readonly saved = signal(false);

  async ngOnInit(): Promise<void> {
    this.screenshotsFolder.set((await this.library.getSetting(SCREENSHOTS_FOLDER_KEY)) ?? '');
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
