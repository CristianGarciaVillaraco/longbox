import { chromium, type Page } from '@playwright/test';

/** Encapsula la interacción con la pantalla de biblioteca (scan + confirmación). */
export class LibraryRobot {
  private constructor(private readonly page: Page) {}

  static async connect(): Promise<LibraryRobot> {
    const browser = await chromium.connectOverCDP('http://localhost:9222');
    const page = browser.contexts()[0].pages()[0];
    return new LibraryRobot(page);
  }

  /** "Añadir biblioteca" vive embebido dentro de Ajustes, no en su propia ruta. */
  async gotoAdd(): Promise<void> {
    await this.page.locator('a.icon-button[routerLink="/settings"]').click();
    await this.page.locator('.roots').waitFor();
  }

  /**
   * El selector real de carpeta es un diálogo nativo de Windows que
   * Playwright no puede manejar — para e2e, se registra la carpeta
   * llamando directamente al puente de Tauri (lo mismo que haría el
   * diálogo tras elegir una ruta).
   */
  async addRootDirectly(path: string): Promise<void> {
    await this.page.evaluate(async (p) => {
      const bridge = (window as unknown as { __TAURI_INTERNALS__: { invoke: Function } })
        .__TAURI_INTERNALS__;
      await bridge.invoke('add_root', { path: p });
    }, path);
    // Nada de page.reload(): sobre el protocolo custom de Tauri eso
    // puede tirar abajo el target de CDP. Re-entra a Ajustes navegando
    // dentro de la SPA para que ngOnInit vuelva a pedir las roots.
    await this.page.getByRole('link', { name: 'Volver' }).click();
    await this.page.locator('a.icon-button[routerLink="/settings"]').click();
    await this.page.locator('.roots').waitFor();
  }

  async scanRoot(path: string): Promise<void> {
    await this.page.locator('.root-scan', { hasText: path }).click();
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
    return this.page.locator('.card-footer .name');
  }

  errorMessage() {
    return this.page.locator('p.error');
  }
}
