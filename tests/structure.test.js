import assert from 'node:assert/strict';
import { readdirSync, readFileSync } from 'node:fs';
import { test } from 'node:test';

const read = (path) => readFileSync(new URL(`../${path}`, import.meta.url), 'utf8');
const scripts = readdirSync(new URL('../src/js', import.meta.url)).map((name) => [name, read(`src/js/${name}`)]);

test('chaque commande appelée par l’interface existe dans Vesper', () => {
  const handlers = read('src-tauri/src/lib.rs').split('generate_handler![')[1].split('])')[0];
  const known = new Set([...handlers.matchAll(/::(\w+),/g)].map((m) => m[1]));
  const called = scripts.flatMap(([, code]) =>
    [...code.matchAll(/(?:invokeBackend|musicCommand|invoke)\(\s*'(\w+)'/g)].map((m) => m[1])
  );
  assert.ok(called.length > 40);
  assert.deepEqual([...new Set(called)].filter((cmd) => !known.has(cmd)), []);
});

test('l’interface ne charge rien sur internet pour s’afficher', () => {
  for (const path of ['src/index.html', 'src/overlay.html', 'src/styles.css', 'src/notifications.css', 'src/fonts.css', 'src/keyboard.css', 'src-tauri/tauri.conf.json']) {
    assert.doesNotMatch(read(path), /fonts\.(googleapis|gstatic)\.com/, path);
  }
});
