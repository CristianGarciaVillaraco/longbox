import { spawn, type ChildProcess } from 'node:child_process';
import { mkdtempSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import path from 'node:path';

const CDP_VERSION_URL = 'http://localhost:9222/json/version';
const BINARY_PATH = path.resolve(__dirname, '../src-tauri/target/debug/longbox.exe');

async function waitForCdp(timeoutMs = 20_000): Promise<void> {
  const start = Date.now();
  while (Date.now() - start < timeoutMs) {
    try {
      const res = await fetch(CDP_VERSION_URL);
      if (res.ok) return;
    } catch {
      // la app todavía no ha levantado el puerto CDP
    }
    await new Promise((resolve) => setTimeout(resolve, 300));
  }
  throw new Error(`CDP no respondió en ${CDP_VERSION_URL} tras ${timeoutMs}ms`);
}

export default async function globalSetup(): Promise<() => Promise<void>> {
  // DB propia y desechable por tanda de e2e — nunca la SQLite real de
  // desarrollo (antes se mezclaban y dejaba series de prueba residuales).
  const dbDir = mkdtempSync(path.join(tmpdir(), 'longbox-e2e-db-'));
  const dbPath = path.join(dbDir, 'longbox.sqlite3');

  const child: ChildProcess = spawn(BINARY_PATH, [], {
    stdio: 'ignore',
    env: { ...process.env, LONGBOX_DB_PATH: dbPath }
  });

  try {
    await waitForCdp();
  } catch (error) {
    child.kill();
    throw error;
  }

  return async () => {
    child.kill();
    rmSync(dbDir, { recursive: true, force: true });
  };
}
