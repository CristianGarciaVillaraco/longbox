import { test, expect } from '@playwright/test';
import { mkdtempSync, mkdirSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import path from 'node:path';
import { LibraryRobot } from '../robots/library.robot';

test('arrastrar una carpeta cae en la pantalla de confirmación de siempre', async () => {
  // Carpeta "soltada": ya tiene PDFs empaquetados, nada que extraer/convertir
  // — este flow verifica el cableado (evento → modal → comando →
  // navegación → auto-escaneo), no la extracción en sí (ya cubierta por
  // los tests de Rust de `adapters::import`).
  const dropped = mkdtempSync(path.join(tmpdir(), 'longbox-e2e-dropped-'));
  const seriesName = 'serie arrastrada';
  const seriesDir = path.join(dropped, seriesName);
  mkdirSync(seriesDir);
  writeFileSync(path.join(seriesDir, 'Tomo 1.pdf'), '%PDF-1.4 fake');
  writeFileSync(path.join(seriesDir, 'Tomo 2.pdf'), '%PDF-1.4 fake');

  const destinationRoot = mkdtempSync(path.join(tmpdir(), 'longbox-e2e-dest-'));

  const app = await LibraryRobot.connect();
  await app.gotoAdd();
  // Única carpeta configurada: el flujo no debe preguntar dónde importar,
  // solo el formato de las imágenes sueltas (que aquí no aplica, pero el
  // modal se muestra igual — se confirma "Empaquetar en PDF" sin efecto).
  await app.addRootDirectly(destinationRoot);
  // El listener de arrastrar-soltar solo vive montado en la biblioteca.
  await app.gotoLibrary();

  // El listener de `onDragDropEvent` se registra de forma async en
  // `ngOnInit` (varias llamadas a `listen()` por debajo) — el DOM puede
  // existir antes de que termine de suscribirse. Reemitir es inofensivo
  // (no importa nada hasta confirmar formato), así que se reintenta en
  // vez de adivinar un `waitForTimeout` fijo.
  await expect(async () => {
    await app.dropPaths([seriesDir]);
    await expect(app.importFormatModal()).toBeVisible({ timeout: 1000 });
  }).toPass({ timeout: 10_000 });
  await app.screenshot('import-01-modal-formato');
  await app.clickPackAsPdf();

  // Tras importar, navega sola a Ajustes y auto-escanea la ruta resultante.
  await expect(app.seriesNameInputs()).toHaveValue(seriesName);
  await expect(app.titleRows()).toHaveCount(2);
  await app.screenshot('import-02-confirmacion-auto-escaneada');

  await app.clickConfirmAndSave();
  // Sin asumir que es la única serie: la base de datos del e2e es
  // compartida entre todos los flows de la misma tanda.
  await expect(app.seriesHeadingsOnLibraryPage().filter({ hasText: seriesName })).toHaveCount(1);
  await app.screenshot('import-03-guardada-en-biblioteca');
});
