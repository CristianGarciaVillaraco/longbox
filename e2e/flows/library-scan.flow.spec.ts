import { test, expect } from '@playwright/test';
import { mkdtempSync, mkdirSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import path from 'node:path';
import { LibraryRobot } from '../robots/library.robot';

test('escanea una carpeta real y agrupa por carpeta inmediata', async () => {
  const root = mkdtempSync(path.join(tmpdir(), 'longbox-e2e-'));
  const seriesDir = path.join(root, 'serie de prueba');
  mkdirSync(seriesDir);
  writeFileSync(path.join(seriesDir, 'Tomo 1.pdf'), '%PDF-1.4 fake');
  writeFileSync(path.join(seriesDir, 'Tomo 2.pdf'), '%PDF-1.4 fake');

  const app = await LibraryRobot.connect();
  await app.setRootPath(root);
  await app.clickScan();

  await expect(app.seriesHeadings()).toHaveText(['serie de prueba (2)']);
});
