import { test, expect } from '@playwright/test';
import { mkdtempSync, mkdirSync, writeFileSync, readFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import path from 'node:path';
import { LibraryRobot } from '../robots/library.robot';

interface LibraryExportFixture {
  format_version: number;
  roots: string[];
  series: { name: string }[];
}

test('exportar y luego importar restaura la carpeta raíz que se había quitado', async () => {
  const seriesName = 'serie respaldo e2e';
  const root = mkdtempSync(path.join(tmpdir(), 'longbox-e2e-'));
  const seriesDir = path.join(root, seriesName);
  mkdirSync(seriesDir);
  writeFileSync(path.join(seriesDir, 'Tomo 1.pdf'), '%PDF-1.4 fake');

  const app = await LibraryRobot.connect();
  await app.gotoAdd();
  await app.addRootDirectly(root);
  await app.scanRoot(root);
  await expect(app.seriesNameInputs()).toHaveValue(seriesName);
  await app.clickConfirmAndSave();
  await expect(app.seriesHeadingsOnLibraryPage().filter({ hasText: seriesName })).toHaveCount(1);

  const backupPath = path.join(
    mkdtempSync(path.join(tmpdir(), 'longbox-e2e-backup-')),
    'backup.json',
  );
  await app.exportLibraryDirectly(backupPath);

  const backup: LibraryExportFixture = JSON.parse(readFileSync(backupPath, 'utf-8'));
  expect(backup.format_version).toBe(1);
  expect(backup.roots).toContain(root);
  expect(backup.series.some((s) => s.name === seriesName)).toBe(true);

  // Simula perder la configuración de carpetas (sin tocar el PDF real en
  // disco ni la serie ya guardada) — justo lo que un backup debe poder
  // devolver, ya que las rutas raíz son "cómo organizamos las carpetas",
  // información aparte de las series/tomos.
  await app.gotoAdd();
  await app.removeRoot(root);
  await expect(app.rootRow(root)).toHaveCount(0);

  const summary = await app.importLibraryDirectly(backupPath);
  expect(summary.roots).toBeGreaterThanOrEqual(1);

  await expect(app.rootRow(root)).toHaveCount(1);

  // Deja el estado como lo espera el siguiente spec de la tanda (empieza
  // en Biblioteca, no en Ajustes).
  await app.gotoLibrary();
});
