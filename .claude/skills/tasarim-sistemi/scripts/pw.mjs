// Ortak Playwright yükleyici. Sıra: PLAYWRIGHT_DIR (node_modules'ı olan klasör) > çalışma dizini > betiğin konumu.
// Tarayıcı: EXE ortam değişkeni (headless shell yolu) > ~/Library/Caches/ms-playwright altındaki en yeni chromium_headless_shell > Playwright'ın kendi seçimi.
import { createRequire } from 'node:module';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';

function loadPlaywright() {
  const bases = [process.env.PLAYWRIGHT_DIR, process.cwd(), path.dirname(new URL(import.meta.url).pathname)].filter(Boolean);
  for (const b of bases) {
    try { return createRequire(path.join(path.resolve(b), 'x.js'))('playwright'); } catch {}
  }
  throw new Error('playwright bulunamadı: çalışma klasöründe `PLAYWRIGHT_SKIP_BROWSER_DOWNLOAD=1 npm i --no-save playwright@1.57.0` çalıştır ya da PLAYWRIGHT_DIR ver');
}

function findExe() {
  if (process.env.EXE) return process.env.EXE;
  const cache = path.join(os.homedir(), 'Library/Caches/ms-playwright');
  try {
    const dirs = fs.readdirSync(cache).filter(d => d.startsWith('chromium_headless_shell-')).sort().reverse();
    for (const d of dirs) {
      const sub = fs.readdirSync(path.join(cache, d)).find(s => s.startsWith('chrome-headless-shell'));
      if (!sub) continue;
      const exe = path.join(cache, d, sub, 'chrome-headless-shell');
      if (fs.existsSync(exe)) return exe;
    }
  } catch {}
  return undefined; // Playwright kendi tarayıcısını arar
}

export async function launch() {
  const { chromium } = loadPlaywright();
  const executablePath = findExe();
  return chromium.launch(executablePath ? { executablePath } : {});
}

export function args(argv = process.argv.slice(2)) {
  const pos = [], opt = {};
  for (const a of argv) {
    const m = /^--([^=]+)(?:=(.*))?$/.exec(a);
    if (m) opt[m[1]] = m[2] ?? true; else pos.push(a);
  }
  return { pos, opt };
}
