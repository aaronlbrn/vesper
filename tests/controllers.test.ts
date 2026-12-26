// Manettes : une batterie par manette, et un en-tête réduit à l'essentiel sur la télé
import assert from 'node:assert/strict';
import { after, afterEach, beforeEach, test } from 'node:test';
import { calls, errors, press, replies, settle, state, tap } from './helpers.js';

const { getHeaderButtons, renderHeader } = await import('../src/js/header.js');
const { setUsingPad, showToast } = await import('../src/js/feedback.js');
const { refreshBattery } = await import('../src/js/controller-help.js');
const { showScreen } = await import('../src/js/home.js');
const { closeQuickMenu, openQuickMenu, showQuickPage } = await import('../src/js/quick-menu.js');
const $$ = (sel: string) => [...window.document.querySelectorAll<HTMLElement>(sel)];
const TV = { tv_mode_active: true, stream_mode_active: false, pending_crash_recovery: false, active_game_title: null, last_actions: [] };
const right = () => getHeaderButtons().filter((b) => b.closest('.tv-header-right')).map((b) => b.id);
const pad = (id: string, name: string, percent: number | null, rough = false) => ({
  id, name, battery: percent === null ? null : { percent, charging: false, rough }
});

const APP_UPDATE = state.appUpdate;

after(() => setTimeout(() => process.exit(), 50));

beforeEach(() => {
  calls.length = 0;
  errors.length = 0;
  state.tvStatus = { ...TV } as never;
  state.padBattery = null;
  state.pads = [];
  replies.pad_battery = null;
  replies.pad_levels = [];
  showScreen('home');
});

afterEach(() => {
  closeQuickMenu();
  state.updates = [];
  state.appUpdate = APP_UPDATE;
});

test('sur la télé, à la manette : les mêmes boutons qu’au Bureau', () => {
  state.updates = [{ title: 'A' } as never];
  state.appUpdate = { ...APP_UPDATE, state: 'ready', version: '9.9.9' } as never;
  setUsingPad(true);
  renderHeader();
  const onTv = right();
  for (const id of ['btnAppUpdate', 'btnToggleTvMode', 'btnSearch', 'btnAddGame', 'btnUpdates', 'btnOpenSettings', 'btnQuickMenu', 'btnProfile']) assert.ok(onTv.includes(id), id);
  state.tvStatus = { ...TV, tv_mode_active: false } as never;
  renderHeader();
  assert.deepEqual(right(), onTv);
  state.tvStatus = { ...TV } as never;
  showScreen('library');
  assert.ok(right().includes('btnFilters') && !right().includes('btnSearch'), 'les filtres remplacent la recherche, comme avant');
});

test('à la souris, ou au bureau, chaque bouton reste à portée', () => {
  setUsingPad(false);
  renderHeader();
  for (const id of ['btnToggleTvMode', 'btnOpenSettings', 'btnQuickMenu']) assert.ok(right().includes(id), id);
  state.tvStatus = { ...TV, tv_mode_active: false } as never;
  setUsingPad(true);
  renderHeader();
  for (const id of ['btnToggleTvMode', 'btnOpenSettings', 'btnQuickMenu']) assert.ok(right().includes(id), id);
});

test('prendre la manette ne laisse jamais le choix sur un bouton disparu', async () => {
  setUsingPad(false);
  renderHeader();
  state.zone = 'header';
  state.headerIndex = getHeaderButtons().findIndex((b) => b.id === 'btnProfile');
  renderHeader();
  setUsingPad(true);
  await settle();
  assert.equal(getHeaderButtons()[state.headerIndex].id, 'btnProfile', 'le même bouton reste choisi');

  setUsingPad(false);
  await settle();
  state.headerIndex = getHeaderButtons().findIndex((b) => b.id === 'btnQuickMenu');
  renderHeader();
  setUsingPad(true);
  await settle();
  const chosen = getHeaderButtons()[state.headerIndex];
  assert.ok(chosen, 'un bouton est toujours choisi');
  assert.ok(chosen.classList.contains('nav-focus'));
  state.zone = 'cards';
});

test('ce qui a quitté l’en-tête reste à un bouton de la manette', async () => {
  setUsingPad(true);
  await press('menu');
  assert.equal(state.settings.mode, 'global', 'Options / Menu ouvre les réglages');
  await press('cancel');
  tap('guide');
  await settle();
  assert.ok($$('#quickMenuDock [data-dock-id="tv"]').length, 'le retour au bureau est dans le Centre de contrôle');
});

test('deux manettes : une ligne chacune, avec sa batterie', async () => {
  replies.pad_battery = { percent: 80, charging: false, rough: false };
  replies.pad_levels = [pad('a', 'DualSense', 80), pad('xinput:0', 'Manette Xbox', 15, true), pad('xinput:1', 'Manette Xbox', null)];
  await refreshBattery();
  await openQuickMenu();
  showQuickPage('pad');
  const text = window.document.getElementById('quickMenu')!.textContent!;
  assert.match(text, /DualSense/);
  assert.match(text, /Batterie 80\u00a0%/);
  assert.match(text, /batterie faible/i);
  assert.match(text, /Niveau inconnu/);
});

test('une seule manette : pas de liste, son niveau est déjà dans le titre', async () => {
  replies.pad_battery = { percent: 80, charging: false, rough: false };
  replies.pad_levels = [pad('a', 'DualSense', 80)];
  await refreshBattery();
  await openQuickMenu();
  showQuickPage('pad');
  assert.doesNotMatch(window.document.getElementById('quickMenu')!.textContent!, /DualSense/);
});

test('la manette du joueur 2 prévient aussi, une seule fois, par son nom', async () => {
  const told = () => window.document.getElementById('notifStack')!.textContent! + window.document.getElementById('toast')!.textContent!;
  const clear = () => {
    window.document.getElementById('notifStack')!.innerHTML = '';
    window.document.getElementById('toast')!.textContent = '';
  };
  replies.pad_battery = { percent: 80, charging: false, rough: false };
  replies.pad_levels = [pad('a', 'DualSense 1', 80), pad('b', 'DualSense 2', 60)];
  await refreshBattery();
  clear();
  replies.pad_levels = [pad('a', 'DualSense 1', 80), pad('b', 'DualSense 2', 18)];
  await refreshBattery();
  assert.match(told(), /DualSense 2/);
  clear();
  await refreshBattery();
  assert.equal(told(), '');
  showToast('');
});

test('aucune erreur dans l’interface', () => assert.deepEqual(errors, []));
