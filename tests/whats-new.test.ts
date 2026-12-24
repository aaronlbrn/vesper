// « Quoi de neuf » : les plus gros ajouts, une fois par mise à jour
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { after, beforeEach, test } from 'node:test';
import { calls, dispatchControllerAction, settle, state } from './helpers.js';
import fr from '../src/locales/fr.js';
const js = (name: string) => import(new URL(`../src/js/${name}.js`, import.meta.url).href);
const { WHATS_NEW, checkWhatsNew, newsSince }: typeof import('../src/js/whats-new.js') = await js('whats-new');
const { getGlobalSettings } = await js('settings-global');
const $ = (id: string) => document.getElementById(id);
const gp = () => state.globalProfile;
const saved = () => calls.filter((c) => c.cmd === 'save_global_profile').map((c) => c.args.profile.last_seen_version);
const isOpen = () => $('confirmModal')!.classList.contains('open');
const NEWS = { next: ['x'], '1.10.0': ['whatsnew.pegi'], '1.9.0': ['whatsnew.discord_status', 'whatsnew.ambience_volume'], '1.8.0': [] };
await settle();

after(() => setTimeout(() => process.exit(), 50));
beforeEach(() => {
  calls.length = 0;
  Object.assign(gp(), { setup_completed: true, show_whats_new: true, last_seen_version: '1.9.0' });
  state.appUpdate.current_version = '1.10.0';
});

test('la version actuelle a sa liste, et chaque ajout son texte', () => {
  const { version } = JSON.parse(readFileSync(new URL('../package.json', import.meta.url), 'utf8'));
  assert.ok(WHATS_NEW[version], `whats-new.ts ne dit rien de la ${version} : renommer « next » en '${version}', ou mettre une liste vide`);
  for (const key of Object.values(WHATS_NEW).flat()) assert.ok(fr[key as keyof typeof fr], key);
});

test('les ajouts de chaque version passée, les plus récents d’abord, et jamais ceux à venir', () => {
  assert.deepEqual(newsSince('1.9.0', '1.10.0', NEWS), ['whatsnew.pegi']);
  assert.deepEqual(newsSince('1.8.0', '1.10.0', NEWS), ['whatsnew.pegi', 'whatsnew.discord_status', 'whatsnew.ambience_volume']);
  assert.deepEqual(newsSince(null, '1.9.0', NEWS), NEWS['1.9.0'], 'version d’avant inconnue');
  assert.deepEqual(newsSince('1.10.0', '1.9.0', NEWS), [], 'retour à une version plus ancienne');
});

test('après une mise à jour : une fenêtre, une seule fois', () => {
  checkWhatsNew(NEWS);
  assert.equal(isOpen(), true);
  assert.match($('confirmModalBody')!.textContent, /Vesper 1\.10\.0/);
  assert.equal($('confirmModalBody')!.querySelectorAll<HTMLElement>('li').length, 1);
  dispatchControllerAction('confirm');
  assert.equal(isOpen(), false);
  assert.deepEqual(saved(), ['1.10.0']);
  assert.equal(gp().show_whats_new, true, 'valider ne coupe rien');
  checkWhatsNew(NEWS);
  assert.equal(isOpen(), false);
});

test('« Ne plus afficher » coupe le message, et les Réglages le rendent', () => {
  checkWhatsNew(NEWS);
  dispatchControllerAction('right');
  dispatchControllerAction('confirm');
  assert.deepEqual([isOpen(), gp().show_whats_new], [false, false]);
  gp().last_seen_version = '1.9.0';
  checkWhatsNew(NEWS);
  assert.equal(isOpen(), false);
  assert.equal(gp().last_seen_version, '1.10.0', 'rien de vieux en le rallumant');
  const row = getGlobalSettings().flatMap((c: any) => c.rows || []).find((r: any) => r.label === fr['settings.whats_new']);
  assert.equal(row.value, false);
  row.set(true);
  assert.equal(gp().show_whats_new, true);
});

test('rien au premier démarrage, ni pour une version sans grand ajout', () => {
  Object.assign(gp(), { setup_completed: false, last_seen_version: null });
  checkWhatsNew(NEWS);
  assert.deepEqual([isOpen(), saved()], [false, []]);
  Object.assign(gp(), { setup_completed: true, last_seen_version: '1.7.0' });
  state.appUpdate.current_version = '1.8.0';
  checkWhatsNew(NEWS);
  assert.deepEqual([isOpen(), saved()], [false, ['1.8.0']]);
});

test('le message attend que l’accueil soit libre', (t) => {
  t.mock.timers.enable({ apis: ['setTimeout'] });
  state.launching = { id: 'steam:1' } as never;
  checkWhatsNew(NEWS);
  t.mock.timers.tick(5000);
  assert.equal(isOpen(), false);
  state.launching = null;
  t.mock.timers.tick(1000);
  assert.equal(isOpen(), true);
  dispatchControllerAction('cancel');
  t.mock.timers.tick(5000);
  assert.equal(isOpen(), false);
});
