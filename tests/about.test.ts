// Page « À propos » dans Réglages → Avancé, plus PRIVACY.md et SECURITY.md
import assert from 'node:assert/strict';
import { after, beforeEach, test } from 'node:test';
import { existsSync, readFileSync } from 'node:fs';
import { settle, state } from './helpers.js';

const { closeSettings, openSettings, openSettingsPage } = await import('../src/js/settings.js');
const { setLocale } = await import('../src/js/i18n.js');

after(() => setTimeout(() => process.exit(), 50));

beforeEach(async () => {
  closeSettings();
  setLocale('fr');
  await settle();
});

test('Réglages → Avancé propose « À propos » et ouvre version, confidentialité, sources et licences', () => {
  openSettings('global');
  openSettingsPage('about');
  const rows = [...document.querySelectorAll<HTMLElement>('#settingsRows .set-row')];
  assert.equal(rows.length, 5);
  const full = rows.map((r) => r.textContent || '').join(' ');
  assert.match(full, new RegExp(`Vesper ${state.appUpdate.current_version.replaceAll('.', '\\.')}`));
  assert.match(full, /100\u00a0% local/);
  assert.match(full, /SteamGridDB/);
  assert.match(full, /IGDB/);
  assert.match(full, /Sora/);
  assert.match(full, /Tauri 2/);
});

test('PRIVACY.md et SECURITY.md existent à la racine et couvrent les points essentiels', () => {
  assert.ok(existsSync('PRIVACY.md'));
  assert.ok(existsSync('SECURITY.md'));
  const privacy = readFileSync('PRIVACY.md', 'utf8');
  const security = readFileSync('SECURITY.md', 'utf8');
  assert.match(privacy, /DPAPI/);
  assert.match(privacy, /SteamGridDB/);
  assert.match(privacy, /LRCLIB/);
  assert.match(security, /security\/advisories/);
  assert.match(security, /Minisign/);
});
