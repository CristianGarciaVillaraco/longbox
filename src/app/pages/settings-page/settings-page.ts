import { Component, OnInit, inject, signal } from '@angular/core';
import { RouterLink } from '@angular/router';
import { LucideArrowLeft, LucideFolderOpen } from '@lucide/angular';
import { LibraryService } from '../../library';

const SCREENSHOTS_FOLDER_KEY = 'screenshots_folder';
const PAGE_TURN_ANIMATION_KEY = 'page_turn_animation';

@Component({
  selector: 'app-settings-page',
  imports: [RouterLink, LucideArrowLeft, LucideFolderOpen],
  templateUrl: './settings-page.html',
  styleUrl: './settings-page.css'
})
export class SettingsPage implements OnInit {
  private readonly library = inject(LibraryService);

  protected readonly screenshotsFolder = signal('');
  protected readonly pageTurnAnimation = signal(false);
  protected readonly saved = signal(false);

  async ngOnInit(): Promise<void> {
    this.screenshotsFolder.set((await this.library.getSetting(SCREENSHOTS_FOLDER_KEY)) ?? '');
    this.pageTurnAnimation.set((await this.library.getSetting(PAGE_TURN_ANIMATION_KEY)) === 'on');
  }

  async pickScreenshotsFolder(): Promise<void> {
    const path = await this.library.pickFolder();
    if (!path) return;
    this.screenshotsFolder.set(path);
    await this.library.setSetting(SCREENSHOTS_FOLDER_KEY, path);
    this.flashSaved();
  }

  async toggleAnimation(): Promise<void> {
    const next = !this.pageTurnAnimation();
    this.pageTurnAnimation.set(next);
    await this.library.setSetting(PAGE_TURN_ANIMATION_KEY, next ? 'on' : 'off');
    this.flashSaved();
  }

  private flashSaved(): void {
    this.saved.set(true);
    setTimeout(() => this.saved.set(false), 1500);
  }
}
