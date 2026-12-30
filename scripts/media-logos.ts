/* Dessine les logos des applications multimédia que Discord affiche (docs/images/media), à partir de media-art.ts.
   Edge, présent sur tout Windows, en fait des PNG : Discord ne lit pas le SVG.
   npx tsx scripts/media-logos.ts */
import { execFile } from 'node:child_process';
import { existsSync, mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';
import { promisify } from 'node:util';
import { DRAWN_APPS, mediaLogo } from '../src/js/media-art.js';

const FOLDER = fileURLToPath(new URL('../docs/images/media/', import.meta.url));
const EDGE = ['C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe', 'C:/Program Files/Microsoft/Edge/Application/msedge.exe'].find((p) => existsSync(p));
if (!EDGE) throw new Error('Edge est introuvable');

const run = promisify(execFile);
const temp = mkdtempSync(join(tmpdir(), 'vesper-logos-'));
mkdirSync(FOLDER, { recursive: true });
try {
  for (const id of DRAWN_APPS) {
    const page = join(temp, `${id}.html`);
    const png = join(FOLDER, `${id}.png`);
    rmSync(png, { force: true });
    writeFileSync(page, `<!doctype html><meta charset="utf-8"><style>body{margin:0}img{display:block}</style><img src="${mediaLogo(id)}">`);
    await run(EDGE, [
      '--headless=new', '--disable-gpu', '--hide-scrollbars', '--force-device-scale-factor=1', '--window-size=512,512',
      `--user-data-dir=${join(temp, 'edge')}`, `--screenshot=${png}`, pathToFileURL(page).href
    ], { timeout: 30_000 });
    if (!existsSync(png)) throw new Error(`${id} n'a pas été dessiné`);
    console.log(`${id}.png`);
  }
} finally {
  rmSync(temp, { recursive: true, force: true, maxRetries: 5, retryDelay: 300 });
}
