import { test, expect } from '@playwright/test';
import { mkdtempSync, mkdirSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import path from 'node:path';
import { LibraryRobot } from '../robots/library.robot';

test('remapea una raíz movida de sitio y conserva la serie y el progreso de lectura', async () => {
  const seriesName = 'serie remap e2e';
  const fileName = 'Tomo 1.pdf';

  const oldRoot = mkdtempSync(path.join(tmpdir(), 'longbox-e2e-old-'));
  mkdirSync(path.join(oldRoot, seriesName));
  writeFileSync(path.join(oldRoot, seriesName, fileName), '%PDF-1.4 fake');

  const app = await LibraryRobot.connect();
  await app.gotoAdd();
  await app.addRootDirectly(oldRoot);
  await app.scanRoot(oldRoot);
  await expect(app.seriesNameInputs()).toHaveValue(seriesName);
  await app.clickConfirmAndSave();
  await expect(app.seriesHeadingsOnLibraryPage().filter({ hasText: seriesName })).toHaveCount(1);

  const oldTitleId = path.join(oldRoot, seriesName, fileName);
  await app.saveProgressDirectly(oldTitleId, 7, 20);

  // El backend exige que el archivo ya exista en la ubicación nueva antes
  // de aceptar el remap — aquí se simula que el usuario ya movió la
  // carpeta de verdad en disco.
  const newRoot = mkdtempSync(path.join(tmpdir(), 'longbox-e2e-new-'));
  mkdirSync(path.join(newRoot, seriesName));
  writeFileSync(path.join(newRoot, seriesName, fileName), '%PDF-1.4 fake');

  await app.gotoAdd();
  const summary = await app.remapRootDirectly(oldRoot, newRoot);
  // El id de la serie, una vez guardada, es el nombre que confirmó el
  // usuario, no una ruta — nunca hay nada que remapear ahí. Solo el tomo
  // (su id/file_path real) cambia.
  expect(summary.series).toBe(0);
  expect(summary.titles).toBeGreaterThanOrEqual(1);

  await expect(app.rootRow(oldRoot)).toHaveCount(0);
  await expect(app.rootRow(newRoot)).toHaveCount(1);

  await app.gotoLibrary();
  await expect(app.seriesHeadingsOnLibraryPage().filter({ hasText: seriesName })).toHaveCount(1);

  const newTitleId = path.join(newRoot, seriesName, fileName);
  const progress = await app.loadProgressDirectly(newTitleId);
  expect(progress?.current_page).toBe(7);
});
