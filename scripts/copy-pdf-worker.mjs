// Angular/esbuild no detecta `new URL('pdfjs-dist/...', import.meta.url)`
// como un asset a emitir, así que el worker de pdf.js nunca llegaba a
// servirse y la carga del PDF se quedaba colgada esperando una respuesta
// que no llegaba nunca. Copiamos el worker a public/ para que el glob de
// assets de Angular lo sirva como un archivo estático normal.
import { copyFileSync, mkdirSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const __dirname = dirname(fileURLToPath(import.meta.url));
const root = join(__dirname, '..');
const source = join(root, 'node_modules', 'pdfjs-dist', 'build', 'pdf.worker.min.mjs');
const destDir = join(root, 'public');
const dest = join(destDir, 'pdf.worker.min.mjs');

mkdirSync(destDir, { recursive: true });
copyFileSync(source, dest);
console.log(`pdf.worker.min.mjs copiado a ${dest}`);
