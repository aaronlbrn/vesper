import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { existsSync, readdirSync, readFileSync } from 'node:fs';
import { test } from 'node:test';

const read = (path: string) => readFileSync(new URL(`../${path}`, import.meta.url), 'utf8');
const scripts = readdirSync(new URL('../src/js', import.meta.url)).map((name) => [name, read(`src/js/${name}`)]);

test('chaque commande appelée par l’interface existe dans Vesper', () => {
  const handlers = read('src-tauri/src/lib.rs').split('generate_handler![')[1].split(']')[0];
  const known = new Set([...handlers.matchAll(/::(\w+),/g)].map((m) => m[1]));
  const called = scripts.flatMap(([, code]) =>
    [...code.matchAll(/(?:invokeBackend|musicCommand|invoke)\(\s*'(\w+)'/g)].map((m) => m[1])
  );
  assert.ok(called.length > 40);
  assert.deepEqual([...new Set(called)].filter((cmd) => !known.has(cmd)), []);
});

test('l’interface ne charge rien sur internet pour s’afficher', () => {
  for (const path of ['src/index.html', 'src/overlay.html', ...readdirSync('src/styles').map((name) => `src/styles/${name}`), 'src/notifications.css', 'src/fonts.css', 'src/keyboard.css', 'src-tauri/tauri.conf.json']) {
    assert.doesNotMatch(read(path), /fonts\.(googleapis|gstatic)\.com/, path);
  }
});

test('l’app embarque tout ce que ses pages chargent, et rien en TypeScript', () => {
  const dist = new URL('../dist/', import.meta.url);
  const files = readdirSync(dist, { recursive: true, encoding: 'utf8' }).map((name) => name.replaceAll('\\', '/'));
  assert.deepEqual(files.filter((name) => name.endsWith('.ts')), []);
  const missing: string[] = [];
  for (const name of files.filter((f) => f.endsWith('.html') || f.endsWith('.js'))) {
    const code = readFileSync(new URL(name, dist), 'utf8');
    const loaded = name.endsWith('.html') ? /<script[^>]* src="([^"]+)"/g : /(?:\bfrom |\bimport |\bimport\()'(\.[^']+)'/g;
    for (const [, path] of code.matchAll(loaded)) if (!existsSync(new URL(path, new URL(name, dist)))) missing.push(`${name} : ${path}`);
  }
  assert.deepEqual(missing, []);
});

test('les types de l’interface décrivent bien ce que Rust envoie et reçoit', () => {
  const run = spawnSync(process.execPath, ['--import', 'tsx', 'scripts/rust-types.ts', '--check'], { encoding: 'utf8' });
  assert.equal(run.status, 0, `lancer « npm run types »\n${run.stdout}${run.stderr}`);
});

test('tout le code est en TypeScript', () => {
  const listed = spawnSync('git', ['ls-files', '--cached', '--others', '--exclude-standard', '*.js', '*.mjs', '*.cjs', '*.jsx'], { encoding: 'utf8' });
  assert.deepEqual(listed.stdout.split('\n').filter((name) => name && existsSync(name)), []);
});
