import { test, expect } from '@playwright/test';
import { mkdtempSync } from 'node:fs';
import { tmpdir } from 'node:os';
import path from 'node:path';
import { LibraryRobot } from '../robots/library.robot';

/**
 * Fixtures en `e2e/fixtures/import-arrastrar-soltar/` (dentro del repo,
 * no se borran ni se mueven): pensadas en origen para que el usuario
 * probara a mano arrastrándolas sobre la ventana, promovidas aquí a
 * fixtures de e2e de verdad en vez de mantener una copia duplicada del
 * mismo contenido. `GUIA.md`, en la misma carpeta, sigue documentando
 * cómo probarlas a mano si hace falta.
 *
 * Cubre, en particular, un bug real encontrado probando a mano: sin el
 * fix de agrupación (colapso de carpetas redundantes creadas por la
 * extracción + "subir" por carpetas de paso de un único elemento en
 * `fs_scanner`), una carpeta con un zip dentro, o una carpeta de carpetas
 * con zip, se agrupaba mal (una serie nueva por cada tomo, con el nombre
 * de la subcarpeta en vez del de la serie).
 */
const FIXTURES = path.resolve(__dirname, '../fixtures/import-arrastrar-soltar');

async function importAndConfirm(
  app: LibraryRobot,
  sourcePath: string,
  destinationRoot: string,
): Promise<void> {
  await app.gotoAdd();
  await app.addRootDirectly(destinationRoot);
  await app.gotoLibrary();

  await expect(async () => {
    await app.dropPaths([sourcePath]);
    await app.chooseImportRootIfAsked(destinationRoot);
    await expect(app.importFormatModal()).toBeVisible({ timeout: 1000 });
  }).toPass({ timeout: 10_000 });

  await app.clickPackAsPdf();
}

test('carpeta con PDF directo (sin zip) cae como una sola serie con sus tomos', async () => {
  const destinationRoot = mkdtempSync(path.join(tmpdir(), 'longbox-e2e-dest-'));
  const app = await LibraryRobot.connect();

  await importAndConfirm(
    app,
    path.join(FIXTURES, '01-carpeta-con-pdf', 'Dr. Stone'),
    destinationRoot,
  );

  await expect(app.seriesNameInputs()).toHaveValue('Dr. Stone');
  await expect(app.titleRows()).toHaveCount(2);

  await app.clickConfirmAndSave();
  await expect(app.seriesHeadingsOnLibraryPage().filter({ hasText: 'Dr. Stone' })).toHaveCount(1);
});

test('carpeta con un zip que trae un PDF ya empaquetado se agrupa por el nombre de la carpeta, no del zip', async () => {
  const destinationRoot = mkdtempSync(path.join(tmpdir(), 'longbox-e2e-dest-'));
  const app = await LibraryRobot.connect();

  await importAndConfirm(
    app,
    path.join(FIXTURES, '02-carpeta-con-zip-de-pdf', 'Oyasumi Punpun'),
    destinationRoot,
  );

  // Antes del fix esto se agrupaba como "Tomo 1" (el nombre de la carpeta
  // que crea la extracción del zip), no como "Oyasumi Punpun".
  await expect(app.seriesNameInputs()).toHaveValue('Oyasumi Punpun');
  await expect(app.titleRows()).toHaveCount(1);

  await app.clickConfirmAndSave();
  await expect(app.seriesHeadingsOnLibraryPage().filter({ hasText: 'Oyasumi Punpun' })).toHaveCount(
    1,
  );
});

test('carpeta de carpetas con zip (formatos mixtos pdf/cbz/fotos) cae como UNA serie con 3 tomos', async () => {
  const destinationRoot = mkdtempSync(path.join(tmpdir(), 'longbox-e2e-dest-'));
  const app = await LibraryRobot.connect();

  await importAndConfirm(
    app,
    path.join(FIXTURES, '03-carpeta-de-carpetas-con-zip', 'Vagabond'),
    destinationRoot,
  );
  // Uno de los 3 tomos es solo fotos sueltas: queda pendiente de revisar
  // antes de caer en la confirmación de series de siempre.
  await app.confirmAllPendingImagePages();

  // Antes del fix esto caía como 3 series separadas ("Tomo 1", "Tomo 2",
  // "Tomo 3") en vez de una sola "Vagabond" con sus 3 tomos.
  await expect(app.seriesNameInputs()).toHaveValue('Vagabond');
  await expect(app.titleRows()).toHaveCount(3);

  await app.clickConfirmAndSave();
  await expect(app.seriesHeadingsOnLibraryPage().filter({ hasText: 'Vagabond' })).toHaveCount(1);
});

test('el mismo caso envuelto en un zip exterior (se arrastra el .zip, no una carpeta) agrupa igual', async () => {
  const destinationRoot = mkdtempSync(path.join(tmpdir(), 'longbox-e2e-dest-'));
  const app = await LibraryRobot.connect();

  await importAndConfirm(
    app,
    path.join(FIXTURES, '04-zip-de-todo-lo-anterior', 'Vagabond.zip'),
    destinationRoot,
  );
  await app.confirmAllPendingImagePages();

  await expect(app.seriesNameInputs()).toHaveValue('Vagabond');
  await expect(app.titleRows()).toHaveCount(3);

  await app.clickConfirmAndSave();
  await expect(app.seriesHeadingsOnLibraryPage().filter({ hasText: 'Vagabond' })).toHaveCount(1);
});

test('12 tomos sin padding de ceros se ordenan 1,2...10,11,12 (no alfabético)', async () => {
  const destinationRoot = mkdtempSync(path.join(tmpdir(), 'longbox-e2e-dest-'));
  const app = await LibraryRobot.connect();

  await importAndConfirm(
    app,
    path.join(FIXTURES, '05-orden-tomos-y-paginas', '05a-orden-de-tomos', 'Kingdom'),
    destinationRoot,
  );

  await expect(app.seriesNameInputs()).toHaveValue('Kingdom');
  await expect(app.titleRows()).toHaveCount(12);
  const titles = await app.displayTitleValues();
  expect(titles).toEqual(Array.from({ length: 12 }, (_, i) => `Tomo ${i + 1}`));

  await app.clickConfirmAndSave();
  await expect(app.seriesHeadingsOnLibraryPage().filter({ hasText: 'Kingdom' })).toHaveCount(1);
});

test('imágenes sueltas sin padding se ordenan por número de página y se pueden reordenar antes de crear el PDF', async () => {
  const destinationRoot = mkdtempSync(path.join(tmpdir(), 'longbox-e2e-dest-'));
  const app = await LibraryRobot.connect();

  await importAndConfirm(
    app,
    path.join(
      FIXTURES,
      '05-orden-tomos-y-paginas',
      '05b-orden-de-paginas',
      'Kingdom - sin empaquetar',
    ),
    destinationRoot,
  );

  expect(await app.hasPendingImageReview()).toBe(true);
  const naturalOrder = await app.imagePageFileNames();
  expect(naturalOrder).toEqual(Array.from({ length: 12 }, (_, i) => `pagina ${i + 1}.jpg`));

  // El usuario revisa la propuesta y corrige el orden de las dos primeras
  // páginas con las flechas, antes de confirmar y construir el PDF.
  await app.moveImagePageDown(0);
  await expect(async () => {
    const reordered = await app.imagePageFileNames();
    expect(reordered.slice(0, 2)).toEqual(['pagina 2.jpg', 'pagina 1.jpg']);
  }).toPass({ timeout: 5_000 });

  await app.confirmCurrentImagePages();

  // Antes del fix, el PDF generado subía un nivel y la serie quedaba
  // agrupada bajo el nombre de la carpeta de destino entera, no bajo el
  // de la carpeta soltada.
  await expect(app.seriesNameInputs()).toHaveValue('Kingdom - sin empaquetar');
  await expect(app.titleRows()).toHaveCount(1);

  await app.clickConfirmAndSave();
  await expect(
    app.seriesHeadingsOnLibraryPage().filter({ hasText: 'Kingdom - sin empaquetar' }),
  ).toHaveCount(1);
});
