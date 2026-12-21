import { chromium, type Page } from '@playwright/test';

/** Encapsula la interacción con la pantalla de biblioteca (scan + confirmación). */
export class LibraryRobot {
  private constructor(private readonly page: Page) {}

  static async connect(): Promise<LibraryRobot> {
    const browser = await chromium.connectOverCDP('http://localhost:9222');
    const page = browser.contexts()[0].pages()[0];
    return new LibraryRobot(page);
  }

  async gotoAdd(): Promise<void> {
    await this.page.getByRole('link', { name: 'Añadir biblioteca' }).click();
    await this.page.locator('input[type="text"]').waitFor();
  }

  async setRootPath(path: string): Promise<void> {
    await this.page.locator('.scan-form input[type="text"]').fill(path);
  }

  async clickScan(): Promise<void> {
    await this.page.locator('.scan-form button').click();
  }

  async clickConfirmAndSave(): Promise<void> {
    await this.page.getByRole('button', { name: /Confirmar y guardar|Guardando/ }).click();
  }

  seriesNameInputs() {
    return this.page.locator('.group .series-name');
  }

  titleRows() {
    return this.page.locator('.group li');
  }

  seriesHeadingsOnLibraryPage() {
    return this.page.locator('.series h3');
  }

  errorMessage() {
    return this.page.locator('p.error');
  }
}
