// Petits détails vus du canapé : fenêtres calmes, bords de listes, horloge, onglets, âge conseillé
import assert from 'node:assert/strict';
import { existsSync } from 'node:fs';
import { after, beforeEach, test } from 'node:test';
import { calls, dispatchControllerAction, format, press, replies, settle, state, tap } from './helpers.js';
const js = (name: string) => import(new URL(`../src/js/${name}.js`, import.meta.url).href);
const { openConfirmModal, closeConfirmModal } = await js('confirm');
const { openSettings, leaveSettings } = await js('settings');
const { PEGI_LOGOS } = await js('constants');
const { loopStep } = await js('navigation');
const { renderStoreTabs, showScreen } = await js('home');
const $ = (id: string) => document.getElementById(id);

after(() => setTimeout(() => process.exit(), 50));
beforeEach(() => {
  calls.length = 0;
  state.held = false;
  tap('down');
});

test('la fenêtre de confirmation dit quel bouton annule, à la manette seulement', () => {
  openConfirmModal({ title: 'Retirer ?', message: '', onConfirm() {} });
  assert.equal($('btnConfirmCancel')!.querySelector<HTMLElement>('.pad-only')!.dataset.padBtn, 'cancel');
  assert.equal($('btnConfirmOk')!.querySelector<HTMLElement>('.pad-only'), null);
  assert.equal(document.documentElement.classList.contains('with-pad'), true);
  closeConfirmModal();
});

test('« Où voulez-vous jouer ? » : un seul Annuler, pas d’étiquette qui redit le titre, pas de jargon', async () => {
  Object.assign(state.globalProfile, { desktop_launch_mode: 'ask', resolution: 'native', refresh_hz: 0, hdr_mode: 'keep', audio_device_id: 'tv_auto' });
  state.hardware.displays = [{ id: 'tv', name: 'LG', label: 'LG — HDMI', is_primary: true, resolutions: [], refresh_rates: [] } as never];
  state.globalProfile.target_display = 'tv';
  await (await js('launch')).launchGame(state.games.find((g) => g.id === 'steam:2'));
  const body = $('launchModeModalBody');
  assert.equal(body!.querySelectorAll<HTMLElement>('.setup-badge').length, 0);
  assert.equal(body!.querySelector<HTMLElement>('[data-launch-choice="0"]')!.textContent.replace(/\s+/g, ' ').trim(), 'Lancer sur la Télé LG');
  // Un pour la souris, un pour la manette : jamais les deux à la fois
  assert.ok($('btnLaunchChoiceCancel')!.closest<HTMLElement>('.pointer-only'));
  assert.equal([...body!.querySelectorAll<HTMLElement>('.pad-hints > span')].filter((h) => /Annuler/.test(h.textContent) && !h.closest<HTMLElement>('.pad-only')).length, 0);
  await press('cancel');
  state.gameOverrides['steam:2'] = { resolution: '1920x1080' } as never;
  await (await js('launch')).launchGame(state.games.find((g) => g.id === 'steam:2'));
  assert.match(body!.querySelector<HTMLElement>('[data-launch-choice="0"]')!.textContent, /LG · /, 'un choix fait pour ce jeu se voit');
  assert.doesNotMatch(body!.textContent, /natif|Inchangé/i);
  await press('cancel');
  delete state.gameOverrides['steam:2'];
});

test('au bout d’une liste : une direction maintenue s’arrête, un nouvel appui fait le tour', async () => {
  assert.deepEqual([loopStep(3, 1, 4, false), loopStep(0, -1, 4, false), loopStep(1, 1, 4, true)], [0, 3, 2]);
  assert.deepEqual([loopStep(3, 1, 4, true), loopStep(0, -1, 4, true)], [3, 0]);

  openSettings('global');
  state.settings.zone = 'rows';
  state.settings.row = 0;
  dispatchControllerAction('up', 'playstation', true);
  assert.equal(state.settings.row, 0);
  dispatchControllerAction('up', 'playstation');
  assert.ok(state.settings.row > 0);
  leaveSettings();
  window.dispatchEvent(new window.KeyboardEvent('keydown', { key: 'ArrowDown', repeat: true }));
  assert.equal(state.held, true, 'une flèche maintenue aussi');
});

test('l’heure s’écrit comme la langue l’écrit', async () => {
  const { setLocale } = await js('i18n');
  const evening = new Date(2026, 0, 2, 21, 5);
  const said = (locale: any) => (setLocale(locale), format.formatTime(evening).replace(/\s/g, ' '));
  try {
    assert.equal(said('fr'), '21:05');
    assert.equal(said('en'), '9:05 PM');
    assert.equal(said('de'), '21:05');
    assert.equal(format.formatTime(new Date(2026, 0, 2, 9, 5)), '09:05');
  } finally {
    setLocale('auto');
  }
});

test('dans Stockage, Gauche ne ferme pas la page : elle change l’affichage, comme Droite', async () => {
  replies.storage_overview = { total_games_bytes: 5e9, drives: [{ drive: 'C:\\', total_bytes: 1e12, free_bytes: 4e11, games_bytes: 5e9 }], games: [{ game_id: 'steam:2', title: 'jeu 2', store_id: 'steam', store_name: 'steam', install_dir: 'C:\\j', drive: 'C:\\', bytes: 5e9, cover_data_url: null }] };
  openSettings('global', null, 'storage');
  await settle();
  state.storage.drive = 'C:\\';
  const { mode } = state.storage;
  await press('left');
  assert.equal(state.settings.page, 'storage', 'toujours dans la page');
  assert.notEqual(state.storage.mode, mode);
  await press('cancel');
  leaveSettings();
});

test('un onglet de boutique qui dépasse s’efface au bord au lieu d’être coupé net', () => {
  const list = $('storeTabList');
  const size = (scrollWidth: any, scrollLeft: any) => {
    Object.defineProperties(list, {
      scrollWidth: { value: scrollWidth, configurable: true },
      clientWidth: { value: 400, configurable: true },
      scrollLeft: { value: scrollLeft, writable: true, configurable: true }
    });
    list!.dispatchEvent(new window.Event('scroll'));
    return [list!.classList.contains('more-before'), list!.classList.contains('more-after')];
  };
  showScreen('library');
  renderStoreTabs();
  assert.deepEqual(size(400, 0), [false, false]);
  assert.deepEqual(size(900, 0), [false, true]);
  assert.deepEqual(size(900, 200), [true, true]);
  assert.deepEqual(size(900, 500), [true, false]);
  showScreen('home', { fresh: true });
});

test('l’âge conseillé montre le logo PEGI, et rien pour un âge inconnu', () => {
  const page = document.createElement('div');
  page.innerHTML = ['16', '!', 'x', null].map((age) => format.pegiHtml(age, 'pegi')).join('');
  const logos = [...page.querySelectorAll<HTMLImageElement>('img.pegi')];
  assert.deepEqual(logos.map((l) => [l.getAttribute('src'), l.alt]), [['assets/pegi/16.svg', 'PEGI 16'], ['assets/pegi/parental.png', 'PEGI, accord parental recommandé']]);
  for (const logo of Object.values(PEGI_LOGOS)) assert.ok(existsSync(new URL(`../src/assets/pegi/${logo}`, import.meta.url)), logo as never);
});
