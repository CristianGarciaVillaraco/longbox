import { test, expect } from '@playwright/test';
import { mkdtempSync, mkdirSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import path from 'node:path';
import { LibraryRobot } from '../robots/library.robot';

test('escanea, confirma y guarda una carpeta real agrupada por carpeta inmediata', async () => {
  // Nombre único por ejecución: la app persiste en la SQLite real de
  // desarrollo (no hay DB de test aislada), así que un nombre fijo
  // acumularía títulos de ejecuciones anteriores y rompería la aserción.
  const seriesName = `serie de prueba ${Date.now()}`;
  const root = mkdtempSync(path.join(tmpdir(), 'longbox-e2e-'));
  const seriesDir = path.join(root, seriesName);
  mkdirSync(seriesDir);
  writeFileSync(path.join(seriesDir, 'Tomo 1.pdf'), '%PDF-1.4 fake');
  writeFileSync(path.join(seriesDir, 'Tomo 2.pdf'), '%PDF-1.4 fake');

  const app = await LibraryRobot.connect();
  await app.gotoAdd();
  await app.setRootPath(root);
  await app.clickScan();

  await expect(app.seriesNameInputs()).toHaveValue(seriesName);
  await expect(app.titleRows()).toHaveCount(2);

  await app.clickConfirmAndSave();

  // Guardar navega de vuelta a la biblioteca y debe verse ya persistido.
  await expect(app.seriesHeadingsOnLibraryPage().filter({ hasText: seriesName })).toContainText(
    `${seriesName} (2)`
  );
});
