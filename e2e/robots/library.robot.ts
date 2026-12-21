import { chromium, type Page } from '@playwright/test';

/** Encapsula la interacción con la pantalla de biblioteca (input + escaneo). */
export class LibraryRobot {
  private constructor(private readonly page: Page) {}

  static async connect(): Promise<LibraryRobot> {
    const browser = await chromium.connectOverCDP('http://localhost:9222');
    const page = browser.contexts()[0].pages()[0];
    return new LibraryRobot(page);
  }

  async setRootPath(path: string): Promise<void> {
    await this.page.locator('input[type="text"]').fill(path);
  }

  async clickScan(): Promise<void> {
    await this.page.locator('button', { hasText: /Escanear|Escaneando/ }).click();
  }

  seriesHeadings() {
    return this.page.locator('article h2');
  }

  errorMessage() {
    return this.page.locator('p.error');
  }
}
