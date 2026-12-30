// Les nouveaux venus et les mises à jour prennent deux fichiers différents : GitHub les compte à part
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import { badge, installs } from '../.github/downloads.js';

const read = (path: string) => readFileSync(new URL(`../${path}`, import.meta.url), 'utf8');
const release = (counts: Record<string, number>) => ({
  assets: Object.entries(counts).map(([name, download_count]) => ({ name, download_count })),
});

test('seul l’installateur compte, dans toutes les versions', () => {
  assert.equal(installs([
    release({ 'latest.json': 500, 'Vesper_1.3.0_x64-setup.exe': 7, 'Vesper_1.3.0_x64-update.exe': 40, 'Vesper_1.3.0_x64-update.exe.sig': 2 }),
    release({ 'latest.json': 12, 'Vesper_1.2.1_x64-setup.exe': 5, 'Vesper_1.2.1_x64-setup.exe.sig': 1 }),
    release({}),
  ]), 12);
});

test('le badge montre le nombre, abrégé quand il devient grand', () => {
  assert.deepEqual(badge(102), { schemaVersion: 1, label: 'downloads', message: '102' });
  assert.equal(badge(12_345).message, '12.3K');
});

test('les mises à jour automatiques ont leur propre fichier, et l’installateur garde son nom', () => {
  const workflow = read('.github/workflows/release.yml');
  assert.match(workflow, /assetNamePattern: '\[name\]_\[version\]_\[arch\]-update\[ext\]'/);
  assert.match(workflow, /gh release upload .*_x64-setup\.exe/);
});

test('l’installateur est en ligne avant l’annonce sur Discord', () => {
  const workflow = read('.github/workflows/release.yml');
  const upload = workflow.indexOf('gh release upload');
  assert.ok(upload > workflow.indexOf('tauri-apps/tauri-action'));
  assert.ok(upload < workflow.indexOf('npx tsx .github/discord-release.ts'));
});

test('le nombre se met à jour tout seul', () => {
  const workflow = read('.github/workflows/downloads.yml');
  assert.match(workflow, /schedule:\s+- cron:/);
  assert.match(workflow, /npx tsx \.github\/downloads\.ts/);
});

for (const page of ['README.md', ...['fr', 'es', 'de', 'it', 'pt', 'ru', 'ja', 'zh'].map((lang) => `docs/README.${lang}.md`)]) {
  test(`${page} montre le nombre de téléchargements`, () => {
    const url = encodeURIComponent('https://raw.githubusercontent.com/aaronlbrn/vesper/stats/downloads.json');
    assert.ok(read(page).includes(`https://img.shields.io/endpoint?url=${url}&`));
  });
}
