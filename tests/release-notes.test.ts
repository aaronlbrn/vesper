import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import { releaseNotes } from '../.github/release-notes.js';

const read = (path: string) => readFileSync(new URL(`../${path}`, import.meta.url), 'utf8');
const CHANGELOG = [
  '# Changelog',
  '',
  '## [Non publié]',
  '- Pas encore',
  '',
  '## [1.1.0] — Titre & suite',
  '',
  '### Nouveautés',
  '- **Un** : deux',
  '',
  '## [1.0.0] — Avant',
  '- Ancien',
  '',
].join('\n');

test('une release montre ses changements, et seulement les siens', () => {
  assert.equal(releaseNotes(CHANGELOG, '1.1.0'), '**Titre & suite**\n\n### Nouveautés\n- **Un** : deux');
  assert.equal(releaseNotes(CHANGELOG, '1.0.0'), '**Avant**\n\n- Ancien');
});

test('les fins de ligne de Windows ne changent rien au texte', () => {
  assert.equal(releaseNotes(CHANGELOG.replaceAll('\n', '\r\n'), '1.0.0'), '**Avant**\n\n- Ancien');
});

test('une version absente du CHANGELOG arrête la publication', () => {
  assert.throws(() => releaseNotes(CHANGELOG, '2.0.0'), /2\.0\.0/);
});

test('les changements de la version actuelle sont écrits', () => {
  assert.ok(releaseNotes(read('CHANGELOG.md'), JSON.parse(read('package.json')).version).length > 80);
});

test('la publication utilise ce texte', () => {
  const workflow = read('.github/workflows/release.yml');
  assert.match(workflow, /npx tsx \.github\/release-notes\.ts/);
  assert.match(workflow, /releaseBody: \$\{\{ steps\.notes\.outputs\.body \}\}/);
});
