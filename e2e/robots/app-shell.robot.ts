import { chromium, type Page } from '@playwright/test';

/** Encapsula la conexión CDP y las acciones sobre el shell raíz de la app. */
export class AppShellRobot {
  private constructor(private readonly page: Page) {}

  static async connect(): Promise<AppShellRobot> {
    const browser = await chromium.connectOverCDP('http://localhost:9222');
    const context = browser.contexts()[0];
    const page = context.pages()[0];
    return new AppShellRobot(page);
  }

  /** Cabecera de la biblioteca (ruta inicial) — no hay chrome propio de la app. */
  heading() {
    return this.page.locator('h2').first();
  }
}
