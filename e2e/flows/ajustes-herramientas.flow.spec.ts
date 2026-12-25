import { test, expect } from '@playwright/test';
import path from 'node:path';
import { LibraryRobot } from '../robots/library.robot';

/**
 * Fixture en `e2e/fixtures/ajustes-carpeta-ejemplo/` (dentro del repo):
 * una carpeta con un único PDF real, pensada para añadir como raíz sin
 * consumirla (escanear solo lee, nunca mueve ni borra). Cubre el reparto
 * de pantallas: "Añadir biblioteca" y "Crear PDF desde imágenes" ya no
 * viven embebidas en Ajustes, y las carpetas configuradas tienen un
 * icono para abrirlas en el explorador.
 */
const ROOT = path.resolve(__dirname, '../fixtures/ajustes-carpeta-ejemplo/Vinland Saga');

test('añadir una carpeta, escanearla navega a /import, y Herramientas navega a /pdf-creator', async () => {
  const app = await LibraryRobot.connect();

  await app.gotoAdd();
  await app.addRootDirectly(ROOT);
  await expect(app.rootRow(ROOT)).toBeVisible();

  // El icono de abrir en el explorador NO se prueba aquí a propósito:
  // `revealItemInDir` abre una ventana real de Windows Explorer fuera de
  // la webview, que le roba el foco a la app — riesgo real para una
  // tanda de e2e desatendida en CI, aunque no haga falta para esta
  // prueba. Queda cubierto solo por la prueba manual de
  // `doc/pruebas-manuales/ajustes-biblioteca-y-herramientas/GUIA.md`.

  await app.scanRoot(ROOT);
  await expect(app.seriesNameInputs()).toHaveValue('Vinland Saga');
  await expect(app.titleRows()).toHaveCount(1);

  // Volver sin guardar: la ruta se queda en /import hasta confirmar, y
  // el header de esa pantalla vuelve a Ajustes, no a Biblioteca.
  await app.backToSettingsFromSubpage();

  await app.gotoPdfCreatorFromSettings();
  await app.backToSettingsFromSubpage();

  await app.removeRoot(ROOT);
  await expect(app.rootRow(ROOT)).toHaveCount(0);

  // Dejar la app en Biblioteca al terminar: el resto de la tanda de e2e
  // asume que empieza ahí (es la ruta por defecto al arrancar).
  await app.gotoLibrary();
});
