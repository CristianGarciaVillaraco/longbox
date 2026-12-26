import { chromium, expect, type Page } from '@playwright/test';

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
    await this.reenterSettingsToRefreshRoots();
  }

  /**
   * Nada de page.reload(): sobre el protocolo custom de Tauri eso puede
   * tirar abajo el target de CDP. Re-entra a Ajustes navegando dentro de
   * la SPA para que `ngOnInit` vuelva a pedir las roots — hace falta tras
   * cualquier cambio hecho saltándose la UI (añadir/importar) para que la
   * lista en pantalla deje de estar obsoleta.
   */
  private async reenterSettingsToRefreshRoots(): Promise<void> {
    await this.page.getByRole('link', { name: 'Volver' }).click();
    await this.page.locator('a.icon-button[routerLink="/settings"]').click();
    await this.page.locator('.roots').waitFor();
  }

  /**
   * El diálogo nativo de "guardar archivo" tampoco lo puede manejar
   * Playwright — igual que `addRootDirectly`, se llama al comando Tauri
   * de verdad en vez de pasar por el diálogo.
   */
  async exportLibraryDirectly(path: string): Promise<void> {
    await this.page.evaluate(async (p) => {
      const bridge = (window as unknown as { __TAURI_INTERNALS__: TauriBridge })
        .__TAURI_INTERNALS__;
      await bridge.invoke('export_library', { path: p });
    }, path);
  }

  /** Igual que `exportLibraryDirectly`, pero para el diálogo nativo de
   *  "abrir archivo" al restaurar una copia de seguridad. */
  async importLibraryDirectly(
    path: string,
  ): Promise<{ series: number; titles: number; roots: number }> {
    const summary = await this.page.evaluate(async (p) => {
      const bridge = (window as unknown as { __TAURI_INTERNALS__: TauriBridge })
        .__TAURI_INTERNALS__;
      return bridge.invoke('import_library', { path: p });
    }, path);
    await this.reenterSettingsToRefreshRoots();
    return summary as { series: number; titles: number; roots: number };
  }

  /** Igual que `addRootDirectly`: sin diálogo nativo que bypasear aquí,
   *  pero el remap entero (reescribir ids/rutas de series y tomos en la
   *  base de datos) sí hay que invocarlo tal cual lo haría el botón de
   *  Ajustes, para probar el comando de verdad. */
  async remapRootDirectly(
    oldRoot: string,
    newRoot: string,
  ): Promise<{ series: number; titles: number }> {
    const summary = await this.page.evaluate(
      async ({ oldRoot, newRoot }) => {
        const bridge = (window as unknown as { __TAURI_INTERNALS__: TauriBridge })
          .__TAURI_INTERNALS__;
        return bridge.invoke('remap_library_root', { oldRoot, newRoot });
      },
      { oldRoot, newRoot },
    );
    await this.reenterSettingsToRefreshRoots();
    return summary as { series: number; titles: number };
  }

  /** Guarda progreso de lectura sin pasar por el lector — para preparar
   *  el estado de un test antes de ejercitar el remap de verdad. */
  async saveProgressDirectly(
    titleId: string,
    currentPage: number,
    totalPages: number,
  ): Promise<void> {
    await this.page.evaluate(
      async ({ titleId, currentPage, totalPages }) => {
        const bridge = (window as unknown as { __TAURI_INTERNALS__: TauriBridge })
          .__TAURI_INTERNALS__;
        await bridge.invoke('save_progress', {
          progress: { title_id: titleId, current_page: currentPage, total_pages: totalPages },
        });
      },
      { titleId, currentPage, totalPages },
    );
  }

  async loadProgressDirectly(titleId: string): Promise<{ current_page: number } | null> {
    const progress = await this.page.evaluate(async (id) => {
      const bridge = (window as unknown as { __TAURI_INTERNALS__: TauriBridge })
        .__TAURI_INTERNALS__;
      return bridge.invoke('load_progress', { titleId: id });
    }, titleId);
    return progress as { current_page: number } | null;
  }

  async scanRoot(path: string): Promise<void> {
    await this.page.locator('.root-scan', { hasText: path }).click();
  }

  rootRow(path: string) {
    return this.page.locator('.root-row', { hasText: path });
  }

  async removeRoot(path: string): Promise<void> {
    await this.rootRow(path).locator('.root-remove').click();
  }

  /** El header de `/import`/`/pdf-creator` vuelve a Ajustes (no a
   *  Biblioteca) — para probar la navegación sin guardar nada. */
  async backToSettingsFromSubpage(): Promise<void> {
    await this.page.getByRole('link', { name: 'Ajustes' }).click();
    await this.page.locator('.roots').waitFor();
  }

  async gotoPdfCreatorFromSettings(): Promise<void> {
    await this.page.locator('.tool-link').click();
    await this.page.locator('.pdf-creator-page').waitFor();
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

  /** Valores de "título mostrado" en el orden en que se renderizan (el
   *  mismo orden, por `position`, que verá la biblioteca) — para probar
   *  que el orden natural de tomos no se trata como texto plano. */
  async displayTitleValues(): Promise<string[]> {
    return this.page
      .locator('.group .display-title')
      .evaluateAll((inputs) => inputs.map((el) => (el as HTMLInputElement).value));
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

  /** Con más de una carpeta raíz configurada, el import pregunta antes en
   *  cuál — como los flows comparten base de datos (y por tanto raíces)
   *  dentro de la misma tanda de e2e, este paso puede o no aparecer. */
  async chooseImportRootIfAsked(path: string): Promise<void> {
    const modal = this.page.locator('.import-modal', { hasText: 'carpeta la añadimos' });
    if (await modal.isVisible().catch(() => false)) {
      await this.page.getByRole('button', { name: path, exact: true }).click();
    }
  }

  async clickPackAsPdf(): Promise<void> {
    await this.page.getByRole('button', { name: /Empaquetar en PDF/ }).click();
  }

  private imagePagesSection() {
    return this.page.locator('.image-pages');
  }

  /**
   * Tras el click de "Empaquetar en PDF" la navegación a `/import` y el
   * primer escaneo son async — el DOM puede seguir en la pantalla
   * anterior un instante. Espera a que asiente ALGO (la revisión de
   * fotos, o directamente la confirmación de series si no hay nada
   * pendiente) antes de que el llamador decida qué hacer; sin esto,
   * comprobar la visibilidad una sola vez puede pillar el DOM a medio
   * navegar y dar un falso negativo.
   */
  private async waitForImageReviewOrSeriesConfirm(): Promise<void> {
    const anyConfirmGroup = this.page.locator('.confirm .group');
    await expect(async () => {
      const visible =
        (await this.imagePagesSection()
          .isVisible()
          .catch(() => false)) || (await anyConfirmGroup.isVisible().catch(() => false));
      expect(visible).toBe(true);
    }).toPass({ timeout: 15_000 });
  }

  /** true si hay un tomo de fotos sueltas pendiente de revisar ahora mismo. */
  async hasPendingImageReview(): Promise<boolean> {
    await this.waitForImageReviewOrSeriesConfirm();
    return this.imagePagesSection()
      .isVisible()
      .catch(() => false);
  }

  /** Nombres de archivo de las páginas del tomo de fotos en revisión, en
   *  el orden en que se muestran (el mismo que verá el PDF final). */
  async imagePageFileNames(): Promise<string[]> {
    return this.page
      .locator('.image-pages .original')
      .evaluateAll((spans) => spans.map((el) => el.getAttribute('title') ?? ''));
  }

  private imagePageReorderButtons(index: number) {
    return this.page.locator('.image-pages li').nth(index).locator('.reorder button');
  }

  async moveImagePageUp(index: number): Promise<void> {
    await this.imagePageReorderButtons(index).first().click();
  }

  async moveImagePageDown(index: number): Promise<void> {
    await this.imagePageReorderButtons(index).last().click();
  }

  /** Construye el PDF del tomo de fotos en revisión con el orden actual
   *  y espera a que la app avance (al siguiente tomo pendiente, o a la
   *  confirmación de series si era el último) — construir + borrar las
   *  fotos originales + quizás escanear toda la carpeta es async. */
  async confirmCurrentImagePages(): Promise<void> {
    const stepIndicator = this.page.locator('.step-indicator');
    const before = await stepIndicator.textContent().catch(() => null);
    await this.page.getByRole('button', { name: /Convertir a PDF/ }).click();
    await expect(async () => {
      const stillVisible = await this.imagePagesSection()
        .isVisible()
        .catch(() => false);
      if (!stillVisible) return;
      const after = await stepIndicator.textContent().catch(() => null);
      expect(after).not.toBe(before);
    }).toPass({ timeout: 15_000 });
  }

  /**
   * Acepta el orden natural propuesto sin reordenar ningún tomo de fotos
   * pendiente — para los flows a los que solo les importa que el import
   * llegue hasta el final, no el reordenado en sí (eso lo cubren
   * `imagePageFileNames`/`moveImagePageUp`/`moveImagePageDown` en los
   * tests que sí lo prueban). Avanza tomo a tomo hasta que no quede
   * ninguno pendiente.
   */
  async confirmAllPendingImagePages(): Promise<void> {
    for (let i = 0; i < 10; i++) {
      await this.waitForImageReviewOrSeriesConfirm();
      if (
        !(await this.imagePagesSection()
          .isVisible()
          .catch(() => false))
      )
        return;
      await this.confirmCurrentImagePages();
    }
  }

  /** Captura suelta y fácil de abrir (a diferencia de la traza combinada
   *  de toda la tanda) — para revisar visualmente un paso concreto de un
   *  flow sin tener que abrir el visor de trazas. */
  async screenshot(name: string): Promise<void> {
    await this.page.screenshot({ path: `e2e/screenshots/${name}.png` });
  }
}
