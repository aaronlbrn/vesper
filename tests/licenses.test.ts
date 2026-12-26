import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';

const read = (file: string) => readFileSync(new URL(`../${file}`, import.meta.url), 'utf8').replace(/\r\n/g, '\n');

test('les licences tierces suivent les versions livrées et partent avec l’app', () => {
  const lock = new Set([...read('src-tauri/Cargo.lock').matchAll(/name = "(.+)"\nversion = "(.+)"/g)].map((m) => `${m[1]} ${m[2]}`));
  const listed = [...read('THIRD-PARTY-LICENSES.txt').matchAll(/^(\S+ \d\S*)\n {2}License: /gm)].map((m) => m[1]!);
  assert.ok(listed.length > 100);
  assert.deepEqual(listed.filter((name) => !lock.has(name)), [], 'à refaire avec « npm run licenses »');

  const { bundle } = JSON.parse(read('src-tauri/tauri.conf.json'));
  assert.equal(bundle.resources['../THIRD-PARTY-LICENSES.txt'], 'THIRD-PARTY-LICENSES.txt');
});
