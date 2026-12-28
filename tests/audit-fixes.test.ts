// Correctifs de l'audit : marges de la télé, désinstallation, Chrome absent, premier jeu, écran d'attente
import assert from 'node:assert/strict';
import { after, test } from 'node:test';
import { calls, errors, press, replies, settle, state } from './helpers.js';

after(() => setTimeout(() => process.exit(), 50));

const js = (name: string) => import(`../src/js/${name}.js`);
const { showScreen, renderStage } = await js('home');
const { openSettings, closeSettings } = await js('settings');
const last = (cmd: string) => calls.filter((c) => c.cmd === cmd).at(-1);
const root = document.documentElement;

test('marges de la télé : réglées en direct, enregistrées, et jamais au Bureau', async () => {
  const { boxOf } = await js('tv-margin');
  const wasOnTv = state.tvStatus.tv_mode_active;
  state.tvStatus.tv_mode_active = true;
  openSettings('global', 'tv_margin');
  await press('confirm');
  assert.ok(document.querySelector<HTMLElement>('.settings-picker.open [data-tv-margin]'), 'la barre est ouverte');
  await press('left');
  assert.equal(state.globalProfile.tv_margin, 0, 'jamais en dessous de zéro');
  await press('right', 'right', 'right', 'right');
  assert.equal(state.globalProfile.tv_margin, 20);
  assert.equal(root.style.getPropertyValue('--tv-scale'), '0.96');
  assert.ok(root.classList.contains('tv-margin'));
  // Un élément au coin de l'interface resserrée est bien au coin
  const corner = { getBoundingClientRect: () => ({ left: window.innerWidth * 0.02, top: window.innerHeight * 0.02, width: 96, height: 48 }) };
  const box = boxOf(corner);
  assert.ok(Math.abs(box.left) < 0.01 && Math.abs(box.top) < 0.01);
  assert.ok(Math.abs(box.width - 100) < 0.01);
  await press('confirm');
  await settle();
  assert.equal(last('save_global_profile')!.args.profile.tv_margin, 20);
  closeSettings();

  state.tvStatus.tv_mode_active = false;
  renderStage();
  assert.ok(!root.classList.contains('tv-margin'), 'au Bureau, rien ne bouge');
  state.globalProfile.tv_margin = 0;
  state.tvStatus.tv_mode_active = wasOnTv;
});

test('Stockage : Triangle désinstalle après confirmation, et ouvre le dossier d’un jeu ajouté à la main', async () => {
  const game = (id: string, store_id: string, bytes: number) => ({ game_id: id, title: id, store_id, store_name: store_id, install_dir: 'C:\\J', drive: 'C:\\', bytes });
  replies.storage_overview = { drives: [{ drive: 'C:\\', total_bytes: 1e12, free_bytes: 4e11 }], games: [game('steam:1', 'steam', 9e10), game('manual:2', 'manual', 4e10)] };
  replies.uninstall_game = 'uninstaller';
  state.storage = null as never;
  openSettings('global', null, 'storage');
  await settle();
  assert.equal(document.querySelectorAll<HTMLElement>('[data-storage-uninstall]').length, 1);
  const hints = document.getElementById('settingsStorageHints');
  assert.match(hints!.textContent, /Désinstaller/);
  await press('north');
  assert.ok(state.confirmModal.open);
  await press('confirm');
  await settle();
  assert.equal(last('uninstall_game'), undefined, 'Annuler est choisi au départ');
  await press('north', 'right', 'confirm');
  await settle();
  assert.deepEqual(last('uninstall_game')!.args, { gameId: 'steam:1' });

  await press('down');
  assert.doesNotMatch(hints!.textContent, /Désinstaller/, 'l’aide suit le jeu choisi');
  await press('north');
  assert.ok(!state.confirmModal.open);
  assert.deepEqual(last('open_game_folder')!.args, { installDir: 'C:\\J' });
  closeSettings();
  openSettings('global');
  assert.ok(hints!.hidden, 'rien de tout ça dans les autres réglages');
  closeSettings();
  delete replies.storage_overview;
});

test('après une désinstallation, Vesper regarde même quand la boutique est devant', async (t) => {
  const { checkWake, expectChange } = await js('new-games');
  const { hasFocus } = document;
  t.after(() => (document.hasFocus = hasFocus));
  document.hasFocus = () => false;
  const now = Date.now() + 60 * 60000;
  const looked = () => calls.filter((c) => c.cmd === 'look_for_games').length;
  checkWake(now); // le PC a dormi
  await settle();
  const before = looked();
  checkWake(now + 30000);
  await settle();
  assert.equal(looked(), before);
  expectChange(now);
  checkWake(now + 60000);
  await settle();
  assert.equal(looked(), before + 1);
});

test('YouTube TV sans Chrome : la carte le dit, et son bouton mène à Chrome', async () => {
  replies.media_apps_list = [{ id: 'youtube_tv', name: 'YouTube TV', control: 'remote', accent: '#fff', url: 'https://y', default_url: 'https://y', needs_chrome: true }];
  showScreen('media');
  await settle();
  const hero = () => document.getElementById('mediaHero')!.textContent;
  assert.match(hero(), /Google Chrome/);
  document.getElementById('btnMediaMain')!.click();
  await settle();
  assert.deepEqual(last('open_download_page')!.args, { program: 'chrome' });
  assert.equal(last('launch_media_app'), undefined);
  // Installé entre-temps : au retour, la carte redevient normale
  replies.media_apps_list = [{ ...replies.media_apps_list[0], needs_chrome: false }];
  window.dispatchEvent(new window.Event('focus'));
  await settle();
  assert.doesNotMatch(hero(), /Google Chrome/);
  showScreen('home');
});

test('aucun jeu : les boutiques de ce PC s’ouvrent d’ici', async () => {
  const { games } = state;
  replies.installed_launchers = ['steam', 'gog'];
  state.games = [];
  showScreen('home', { fresh: true });
  await settle();
  const labels = [...document.querySelectorAll<HTMLElement>('#gameRail [data-empty-action]')].map((b) => b.textContent);
  assert.deepEqual(labels, ['Ouvrir Steam', 'Ouvrir GOG Galaxy', 'Chercher à nouveau', 'Ajouter un jeu']);
  document.querySelectorAll<HTMLElement>('#gameRail [data-empty-action]')[1].click();
  await settle();
  assert.deepEqual(last('open_launcher')!.args, { store: 'gog' });
  state.games = games;
  renderStage();
});

test('écran d’attente : aussi en Console portable et en Bureau seul', async () => {
  const { checkIdle, isResting, wakeUp } = await js('idle');
  const { hasFocus } = document;
  document.hasFocus = () => true;
  state.tvStatus.tv_mode_active = false;
  for (const mode of ['handheld_mode', 'desktop_only'] as const) {
    state.globalProfile[mode] = true;
    checkIdle(Date.now() + 6 * 60000);
    assert.ok(isResting(), mode);
    wakeUp();
    state.globalProfile[mode] = false;
  }
  document.hasFocus = hasFocus;
});

test('Options d’un jeu : les actions d’abord, ce qui se remplit ensuite', async () => {
  const { getGameSettings } = await js('settings-game');
  const labels = getGameSettings(state.games[0]).map((c: any) => c.label);
  assert.equal(labels[0], 'Bibliothèque');
  assert.ok(labels.indexOf('Votre partie') > labels.indexOf('Images du jeu'));
});

test('aucune erreur imprévue pendant ces essais', () => assert.deepEqual(errors, []));
