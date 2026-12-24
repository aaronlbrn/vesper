import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import { announcement } from '../.github/discord-release.js';

const read = (path: string) => readFileSync(new URL(`../${path}`, import.meta.url), 'utf8');

test('l’annonce Discord porte la version, ses notes et le téléchargement', () => {
  const { content, allowed_mentions, embeds: [embed] } = announcement('## [1.1.0] — Title\n\n### New\n- One\n\n## [1.0.0]\n- Old\n', '1.1.0');
  assert.equal(embed.title, 'Vesper v1.1.0');
  assert.match(embed.url, /\/releases\/tag\/v1\.1\.0$/);
  assert.match(embed.description, /^\*\*Title\*\*\n\n### New\n- One\n\n\*\*\[Download\]/);
  assert.equal(content, `<@&${allowed_mentions.roles[0]}>`);
  assert.match(allowed_mentions.roles[0], /^\d{17,20}$/);
});

test('des notes trop longues pour Discord sont coupées au bout d’une ligne', () => {
  const line = `- ${'x'.repeat(98)}`;
  const { description } = announcement(`## [1.0.0]\n${Array(80).fill(line).join('\n')}\n`, '1.0.0').embeds[0];
  assert.ok(description.length <= 4096);
  assert.match(description, /full changelog/);
  assert.match(description, /Download/);
  for (const text of description.split('\n').filter((text) => text.startsWith('- '))) assert.equal(text, line);
});

test('la publication annonce la version une fois l’installateur en ligne', () => {
  const workflow = read('.github/workflows/release.yml');
  assert.ok(workflow.indexOf('npx tsx .github/discord-release.ts') > workflow.indexOf('tauri-apps/tauri-action'));
});
