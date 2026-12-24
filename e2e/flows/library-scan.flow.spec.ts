import { test, expect } from '@playwright/test';
import { mkdtempSync, mkdirSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import path from 'node:path';
import { LibraryRobot } from '../robots/library.robot';

test('escanea, confirma y guarda una carpeta real agrupada por carpeta inmediata', async () => {
  const seriesName = 'serie de prueba';
  const root = mkdtempSync(path.join(tmpdir(), 'longbox-e2e-'));
  const seriesDir = path.join(root, seriesName);
  mkdirSync(seriesDir);
  writeFileSync(path.join(seriesDir, 'Tomo 1.pdf'), '%PDF-1.4 fake');
  writeFileSync(path.join(seriesDir, 'Tomo 2.pdf'), '%PDF-1.4 fake');

  const app = await LibraryRobot.connect();
  await app.gotoAdd();
  await app.addRootDirectly(root);
  await app.scanRoot(root);

  await expect(app.seriesNameInputs()).toHaveValue(seriesName);
  await expect(app.titleRows()).toHaveCount(2);

  await app.clickConfirmAndSave();

  // Guardar navega de vuelta a la biblioteca y debe verse ya persistido.
  // Sin asumir que es la única serie: la base de datos del e2e es
  // compartida entre todos los flows de la misma tanda.
  await expect(app.seriesHeadingsOnLibraryPage().filter({ hasText: seriesName })).toHaveCount(1);
});
