import { chromium, type Page } from '@playwright/test';

interface TauriBridge {
  invoke(cmd: string, args?: Record<string, unknown>): Promise<unknown>;
}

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
      const bridge = (window as unknown as { __TAURI_INTERNALS__: TauriBridge })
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

  async gotoLibrary(): Promise<void> {
    await this.page.getByRole('link', { name: 'Volver' }).click();
    // No `.catalog`: con la biblioteca vacía es una rejilla CSS sin hijos,
    // colapsa a tamaño cero y Playwright la trata como oculta.
    await this.page.locator('h2', { hasText: 'Biblioteca' }).waitFor();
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

  /**
   * El arrastrar y soltar real lo dispara el SO (WebView2), algo que
   * Playwright no puede simular — se emite el mismo evento interno que
   * Tauri usa para avisar al frontend (`tauri://drag-drop`) a través del
   * puente de eventos (`plugin:event|emit`), igual que `addRootDirectly`
   * bypasea el diálogo nativo de carpeta invocando el comando
   * directamente. Esto ejecuta el código de producción real (el mismo
   * listener `onDragDropEvent` de `LibraryPage`), no un atajo de test.
   */
  async dropPaths(paths: string[]): Promise<void> {
    await this.page.evaluate(async (droppedPaths) => {
      const bridge = (window as unknown as { __TAURI_INTERNALS__: TauriBridge })
        .__TAURI_INTERNALS__;
      // `onDragDropEvent` escucha con `target: { kind: 'Webview', label }`
      // (no un broadcast genérico) — hay que emitir con `emit_to` al mismo
      // target, si no el listener nunca lo recibe.
      await bridge.invoke('plugin:event|emit_to', {
        target: { kind: 'AnyLabel', label: 'main' },
        event: 'tauri://drag-drop',
        payload: { paths: droppedPaths, position: { x: 0, y: 0 } },
      });
    }, paths);
  }

  importFormatModal() {
    return this.page.locator('.import-modal', { hasText: 'imágenes sueltas' });
  }

  async clickPackAsPdf(): Promise<void> {
    await this.page.getByRole('button', { name: /Empaquetar en PDF/ }).click();
  }

  /** Captura suelta y fácil de abrir (a diferencia de la traza combinada
   *  de toda la tanda) — para revisar visualmente un paso concreto de un
   *  flow sin tener que abrir el visor de trazas. */
  async screenshot(name: string): Promise<void> {
    await this.page.screenshot({ path: `e2e/screenshots/${name}.png` });
  }
}
