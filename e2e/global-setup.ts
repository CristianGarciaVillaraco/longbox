import { chromium } from '@playwright/test';
import { spawn, type ChildProcess } from 'node:child_process';
import { mkdtempSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import path from 'node:path';

const CDP_VERSION_URL = 'http://localhost:9222/json/version';
const BINARY_PATH = path.resolve(__dirname, '../src-tauri/target/debug/longbox.exe');
const TRACE_PATH = path.resolve(__dirname, '../test-results/trace.zip');

// En un runner de GitHub Actions recién arrancado, el primer lanzamiento
// de la app (inicialización de WebView2, antivirus escaneando un .exe
// recién compilado, etc.) tarda bastante más que en una máquina de
// desarrollo ya "caliente" — 20s bastaba en local pero se quedaba corto
// ahí (primer run real de CI: "CDP no respondió tras 20000ms"). Subido a
// 60s no bastó tampoco (segundo run real), y como el spawn ignoraba
// stdout/stderr no había forma de ver POR QUÉ — ahora se capturan y se
// vuelcan siempre que falla, para dejar de adivinar a ciegas.
async function waitForCdp(child: ChildProcess, timeoutMs = 60_000): Promise<void> {
  let exited: { code: number | null; signal: NodeJS.Signals | null } | null = null;
  let spawnError: Error | null = null;
  let output = '';
  child.on('exit', (code, signal) => {
    exited = { code, signal };
  });
  // Si el binario no existe o no se puede ejecutar, `spawn` no lanza de
  // forma síncrona: emite este evento más tarde — sin escucharlo, un
  // fallo así se queda exactamente igual de mudo que un cuelgue real.
  child.on('error', (err) => {
    spawnError = err;
  });
  child.stdout?.on('data', (chunk: Buffer) => {
    output += chunk.toString();
  });
  child.stderr?.on('data', (chunk: Buffer) => {
    output += chunk.toString();
  });

  const start = Date.now();
  while (Date.now() - start < timeoutMs) {
    if (spawnError) {
      throw new Error(`No se pudo lanzar la app: ${(spawnError as Error).message}`);
    }
    if (exited) {
      const { code, signal } = exited as { code: number | null; signal: NodeJS.Signals | null };
      throw new Error(
        `La app terminó antes de exponer CDP (code=${code}, signal=${signal})\n--- stdout/stderr ---\n${output}`,
      );
    }
    try {
      const res = await fetch(CDP_VERSION_URL);
      if (res.ok) return;
    } catch {
      // la app todavía no ha levantado el puerto CDP
    }
    await new Promise((resolve) => setTimeout(resolve, 300));
  }
  throw new Error(
    `CDP no respondió en ${CDP_VERSION_URL} tras ${timeoutMs}ms\n--- stdout/stderr acumulado ---\n${output || '(vacío — el proceso no escribió nada)'}`,
  );
}

export default async function globalSetup(): Promise<() => Promise<void>> {
  // DB propia y desechable por tanda de e2e — nunca la SQLite real de
  // desarrollo (antes se mezclaban y dejaba series de prueba residuales).
  const dbDir = mkdtempSync(path.join(tmpdir(), 'longbox-e2e-db-'));
  const dbPath = path.join(dbDir, 'longbox.sqlite3');

  const child: ChildProcess = spawn(BINARY_PATH, [], {
    stdio: ['ignore', 'pipe', 'pipe'],
    env: { ...process.env, LONGBOX_DB_PATH: dbPath },
  });

  try {
    await waitForCdp(child);
  } catch (error) {
    child.kill();
    throw error;
  }

  // Vídeo normal de Playwright no funciona aquí: los tests se conectan a
  // una ventana ya existente vía CDP (`connectOverCDP`), no es Playwright
  // quien crea el contexto, así que la opción `video` del config no tiene
  // ningún efecto. La traza SÍ se puede adjuntar a un contexto ya
  // existente — cubre toda la tanda en un solo archivo (capturas +
  // snapshots DOM + timeline), se abre con `npx playwright show-trace
  // e2e/../test-results/trace.zip`.
  const browser = await chromium.connectOverCDP('http://localhost:9222');
  const context = browser.contexts()[0];
  await context.tracing.start({ screenshots: true, snapshots: true });

  return async () => {
    await context.tracing.stop({ path: TRACE_PATH });
    await browser.close();
    child.kill();
    rmSync(dbDir, { recursive: true, force: true });
  };
}
