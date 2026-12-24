// Exporter et importer les réglages : rien n'est remplacé sans accord, et un mauvais mot de passe se redemande
import assert from 'node:assert/strict';
import { after, beforeEach, test } from 'node:test';
import { calls, press, replies, settle, state } from './helpers.js';
import type { SettingsRow } from '../src/js/types.js';
const { openSettings } = await import('../src/js/settings.js');

after(() => setTimeout(() => process.exit(), 50));

const sent = (cmd: string) => calls.filter((c) => c.cmd === cmd).map((c) => c.args);
const input = () => (document.getElementById('settingsInput') as HTMLInputElement | null);
const picker = () => document.getElementById('settingsPicker');
const toast = () => document.getElementById('toast')!.textContent;

async function open(row: string) {
  openSettings('global', row as never);
  await press('confirm');
  await settle();
}

async function type(password: string) {
  input()!.value = password;
  assert.ok(window.VesperKeyboard.handle('menu'), 'le clavier de la manette est ouvert');
  await settle();
}

beforeEach(() => {
  calls.length = 0;
  sessionStorage.clear();
  state.usingPad = false;
  state.settings.picker = null;
  state.globalProfile.steamgriddb_api_key = null;
  replies.export_settings = true;
  replies.pick_settings_file = { exported_at: 1766500000, has_keys: false };
  replies.import_settings = { 'vesper.library.sort': 'name', 'vesper.night': 'piège' };
});

test('sans clé enregistrée, l’export ne demande pas de mot de passe', async () => {
  localStorage.setItem('vesper.library.sort', 'recent');
  await open('export');
  const [args] = sent('export_settings');
  assert.equal(args.password, '');
  assert.equal(args.page['vesper.library.sort'], 'recent');
  assert.match(args.day, /^\d{4}-\d\d-\d\d$/);
  assert.match(toast(), /exportés/);
});

test('avec des clés, le mot de passe est demandé, et encore s’il est refusé', async () => {
  state.globalProfile.steamgriddb_api_key = '__VESPER_SECRET_SET__';
  replies.export_settings = ({ password }: { password: any }) => (password.length < 8 ? Promise.reject('trop court') : true);
  await open('export');
  assert.deepEqual(sent('export_settings'), []);
  assert.equal(input()!.type, 'text', 'en clair : une faute de frappe rendrait les clés illisibles');
  await type('court');
  assert.match(toast(), /trop court/);
  assert.ok(picker()!.classList.contains('open'));
  await type('assez long');
  assert.equal(sent('export_settings').at(-1).password, 'assez long');
  assert.ok(!picker()!.classList.contains('open'));
});

test('renoncer au fichier ou à la confirmation ne change rien', async () => {
  replies.pick_settings_file = null;
  await open('import');
  assert.equal(state.confirmModal.open, false);
  replies.pick_settings_file = { exported_at: 1766500000, has_keys: false };
  await open('import');
  assert.equal(state.confirmModal.open, true);
  assert.match(document.getElementById('confirmModalBody')!.textContent, /2025/);
  await press('cancel');
  assert.deepEqual(sent('import_settings'), []);
});

test('l’import confirmé écrit ce que la page garde, et rien d’autre', async () => {
  await open('import');
  await press('right', 'confirm');
  await settle();
  assert.equal(sent('import_settings').length, 1);
  assert.equal(localStorage.getItem('vesper.library.sort'), 'name');
  assert.equal(localStorage.getItem('vesper.night'), null);
  assert.equal(sessionStorage.getItem('vesper.imported'), '1');
  const { announceImport } = await import('../src/js/transfer.js');
  announceImport();
  assert.match(toast(), /importés/);
  assert.equal(sessionStorage.getItem('vesper.imported'), null);
});

test('un fichier avec des clés demande son mot de passe, caché', async () => {
  replies.pick_settings_file = { exported_at: 1766500000, has_keys: true };
  replies.import_settings = ({ password }: { password: any }) => (password === 'le bon mot' ? {} : Promise.reject('pas le bon'));
  await open('import');
  await press('right', 'confirm');
  await settle();
  assert.equal(input()!.type, 'password');
  await type('un autre');
  assert.match(toast(), /pas le bon/);
  assert.equal(sessionStorage.getItem('vesper.imported'), null);
  await type('le bon mot');
  assert.equal(sessionStorage.getItem('vesper.imported'), '1');
});
