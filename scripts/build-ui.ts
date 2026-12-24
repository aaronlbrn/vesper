// Fabrique ce que l'app embarque : src/ traduit en JavaScript dans dist/, et le script de YouTube TV
// dans src-tauri/generated/. Lancé par build.rs et par « npm run dev ». « --watch » refait à chaque changement.
import { spawnSync } from 'node:child_process';
import { cpSync, existsSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, rmSync, statSync, watch, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const at = (...parts: string[]) => path.join(root, ...parts);

const files = (dir: string): string[] =>
  readdirSync(dir, { recursive: true, encoding: 'utf8' }).filter((name) => statSync(path.join(dir, name)).isFile());

/** `to` devient la copie de `from`. Un fichier identique n'est pas réécrit : rien à recompiler ni à recharger pour lui */
function mirror(from: string, to: string) {
  const wanted = files(from);
  for (const name of wanted) {
    const target = path.join(to, name);
    const content = readFileSync(path.join(from, name));
    if (existsSync(target) && readFileSync(target).equals(content)) continue;
    mkdirSync(path.dirname(target), { recursive: true });
    writeFileSync(target, content);
  }
  for (const name of files(to)) if (!wanted.includes(name)) rmSync(path.join(to, name));
}

/** src/styles/ en une seule feuille, dans l'ordre des numéros : à force égale, la dernière règle l'emporte */
const styles = () => files(at('src/styles')).sort().map((name) => readFileSync(at('src/styles', name), 'utf8')).join('');

/** Les types disparaissent à la traduction : un fichier qui ne contenait qu'eux n'a rien à faire dans l'app */
const onlyTypes = (code: string) => code.replace(/\/\*[\s\S]*?\*\/|\/\/.*/g, '').trim() === 'export {};';

function build(): boolean {
  const out = mkdtempSync(path.join(tmpdir(), 'vesper-ui-'));
  try {
    const tsc = spawnSync(process.execPath, [at('node_modules/typescript/bin/tsc'), '-p', at('tsconfig.build.json'), '--outDir', out], { cwd: root, stdio: 'inherit' });
    if (tsc.status !== 0) return false;
    for (const name of files(out)) {
      const file = path.join(out, name);
      const code = readFileSync(file, 'utf8');
      if (onlyTypes(code)) rmSync(file);
      // Ajouté par TypeScript aux scripts sans import : celui de YouTube est posé dans une page qui n'est pas la nôtre
      else if (code.startsWith('"use strict";')) writeFileSync(file, code.replace(/^"use strict";\r?\n/, ''));
    }
    cpSync(at('src'), path.join(out, 'src'), { recursive: true, filter: (file) => !file.endsWith('.ts') });
    rmSync(path.join(out, 'src/styles'), { recursive: true });
    writeFileSync(path.join(out, 'src/styles.css'), styles());
    for (const dir of ['dist', 'src-tauri/generated']) mkdirSync(at(dir), { recursive: true });
    mirror(path.join(out, 'src'), at('dist'));
    mirror(path.join(out, 'src-tauri/src'), at('src-tauri/generated'));
    return true;
  } finally {
    rmSync(out, { recursive: true, force: true });
  }
}

const built = build();
if (process.argv.includes('--watch')) {
  let timer: NodeJS.Timeout | undefined;
  watch(at('src'), { recursive: true }, () => {
    clearTimeout(timer);
    timer = setTimeout(() => console.log(build() ? 'Interface à jour' : 'Interface inchangée : erreur ci-dessus'), 100);
  });
} else if (!built) process.exit(1);
