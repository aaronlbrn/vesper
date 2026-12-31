// Le code d'un profil : le pavé, « Qui joue ? » verrouillé au démarrage et au réveil, le bouton PS et Profil → Joueurs
import assert from 'node:assert/strict';
import { after, beforeEach, test } from 'node:test';
import { calls, emit, errors, replies, settle, state, tap } from './helpers.js';
import type { Loose } from './helpers.js';

const { openPrices } = await import('../src/js/deal-prices.js');
const { applyPlayers, closeWho, getPlayerRows, openWho } = await import('../src/js/players.js');
const { hasCode } = await import('../src/js/player-code.js');
const { lockAfterSleep, lockPlayer, unlocked } = await import('../src/js/player-lock.js');
const { closeQuickMenu } = await import('../src/js/quick-menu.js');
const { closeSettings, openSettings } = await import('../src/js/settings.js');
const { applyBootstrap } = await import('../src/js/app.js');
const { tickIdle } = await import('../src/js/idle.js');

after(() => setTimeout(() => process.exit(), 50));

const who = () => document.getElementById('whoScreen')!;
const isOpen = () => who().classList.contains('open');
const text = (sel: string) => who().querySelector(sel)?.textContent || '';
const pad = async (...actions: string[]) => {
  for (const action of actions) tap(action);
  await settle();
};
const key = (code: string, name = '') => window.dispatchEvent(new window.KeyboardEvent('keydown', { code, key: name, bubbles: true, cancelable: true }));
const type = async (digits: string) => {
  for (const d of digits) key(`Digit${d}`);
  await settle();
};
const sent = (cmd: string) => calls.filter((c) => c.cmd === cmd).map((c) => c.args);

const code = (digits = '', extra = {}) => ({ digits: digits && '__VESPER_SECRET_SET__', wrong: 0, wait_until: 0, drops_at: 0, ...extra });

/** Le faux moteur : ses codes, et qui joue */
let codes: Record<string, string> = {};
let active = 'owner';
let extra: Loose = {};
const settings = () => ({
  players: ['owner', 'p-2'].map((id) => ({ id, name: id === 'owner' ? 'Aaron' : 'Léo', color: '#7db4ff', code: code(codes[id], extra[id]) })),
  active_player: active,
  favorite_game_ids: active === 'owner' ? ['steam:1'] : ['gog:8'],
  collections: []
}) as Loose;
const answer = (more: Loose) => ({ open: false, left: 0, wait: 0, kept: false, settings: null, ...more });

beforeEach(() => {
  unlocked();
  closeWho();
  closeSettings();
  closeQuickMenu();
  codes = {};
  extra = {};
  active = 'owner';
  calls.length = 0;
  replies.switch_player = ({ id }: Loose) => ((active = id), settings());
  replies.open_player = ({ id, code: typed }: Loose) => {
    if ((codes[id] || '') !== typed) return answer({ left: 4 });
    active = id;
    return answer({ open: true, settings: settings() });
  };
  replies.set_player_code = ({ id, current, code: next }: Loose) => {
    if (id === active && (codes[id] || '') !== current) return answer({ left: 4 });
    codes[id] = next;
    return answer({ open: true, settings: settings() });
  };
  replies.resumable_game = null;
  applyPlayers(settings());
});

test('un profil avec un code le demande, et s’ouvre au quatrième chiffre', async () => {
  codes = { 'p-2': '1379' };
  applyPlayers(settings());
  openWho();
  assert.equal(who().querySelectorAll('.who-lock').length, 1);
  await pad('right', 'confirm');
  assert.equal(state.profile.id, 'owner');
  assert.match(text('h1'), /Léo/);
  assert.equal(who().querySelector('.code-key.focused-row')?.textContent, '5');
  await pad('up', 'left', 'confirm'); // 1
  assert.equal(who().querySelectorAll('.code-dots .on').length, 1);
  assert.doesNotMatch(who().querySelector('.code-dots')!.outerHTML, /1379|>1</, 'le chiffre reste caché');
  await pad('right', 'right', 'confirm', 'down', 'down', 'left', 'left', 'confirm', 'right', 'right', 'confirm'); // 3 7 9
  assert.deepEqual(sent('open_player'), [{ id: 'p-2', code: '1379' }]);
  assert.equal(state.profile.id, 'p-2');
  assert.deepEqual(state.favoriteGameIds, ['gog:8']);
  assert.equal(isOpen(), false);
});

test('un code faux ne laisse pas entrer, puis il faut attendre', async () => {
  codes = { 'p-2': '1379' };
  applyPlayers(settings());
  openWho();
  await pad('right', 'confirm');
  await type('0000');
  assert.equal(state.profile.id, 'owner');
  assert.match(text('.code-message'), /4/);
  assert.equal(who().querySelectorAll('.code-dots .on').length, 0);

  replies.open_player = () => answer({ wait: 30 });
  await type('0000');
  assert.match(text('.code-message'), /30/);
  await type('1379');
  assert.equal(sent('open_player').length, 2, 'rien ne part pendant l’attente');
  await pad('cancel');
  assert.equal(who().querySelectorAll('.who-card').length, 3, 'rond revient au choix du joueur');
  await pad('cancel');
  assert.equal(isOpen(), false);
});

test('clavier : chiffres d’un AZERTY sans Maj, pavé numérique, et Retour arrière qui efface', async () => {
  codes = { 'p-2': '1379' };
  applyPlayers(settings());
  openWho();
  await pad('right', 'confirm');
  key('Digit1', '&');
  key('Numpad3', '3');
  key('Digit8', '_');
  key('Backspace', 'Backspace');
  assert.equal(who().querySelectorAll('.code-dots .on').length, 2);
  key('Digit7', 'è');
  key('Digit9', 'ç');
  await settle();
  assert.equal(state.profile.id, 'p-2');
});

test('la souris et le doigt', async () => {
  codes = { 'p-2': '5555' };
  applyPlayers(settings());
  openWho();
  who().querySelector<HTMLElement>('[data-who="1"]')!.click();
  await settle();
  for (let i = 0; i < 4; i++) who().querySelector<HTMLElement>('[data-key="4"]')!.click();
  await settle();
  assert.equal(state.profile.id, 'p-2');
});

test('au démarrage : verrouillé, même avec un seul joueur, sans rester, ni ajouter, ni menu', async () => {
  codes = { owner: '2468' };
  const boot = (players: Loose[]) => applyBootstrap({ settings: { ...settings(), players, global_profile: { setup_completed: true } } } as Loose);
  boot(settings().players.slice(0, 1));
  assert.equal(state.locked, true);
  assert.match(text('h1'), /Aaron/, 'un seul joueur : son code tout de suite');
  await pad('cancel', 'cancel', 'cancel');
  assert.equal(isOpen(), true);
  assert.equal(who().querySelector('.who-card strong')?.textContent, 'Aaron');
  assert.equal(who().querySelectorAll('.who-card').length, 1, 'pas de « Ajouter »');

  await pad('guide');
  assert.equal(state.quickMenu.open, false);
  assert.equal(who().querySelectorAll('[data-who-power]').length, 2);
  await pad('cancel', 'confirm');
  await type('2468');
  assert.equal(state.locked, false);
  assert.equal(isOpen(), false);
  await pad('guide');
  assert.equal(state.quickMenu.open, true);
});

test('au démarrage à plusieurs : le choix d’abord, et un profil sans code reste ouvert à tous', async () => {
  codes = { owner: '2468' };
  applyBootstrap({ settings: { ...settings(), global_profile: { setup_completed: true } } } as Loose);
  assert.equal(who().querySelectorAll('.who-card').length, 2);
  await pad('right', 'confirm');
  assert.equal(state.profile.id, 'p-2');
  assert.equal(state.locked, false);
  assert.equal(isOpen(), false);
});

test('au réveil : tout se ferme, et le même réveil ne redemande pas le code', async () => {
  codes = { owner: '2468' };
  applyPlayers(settings());
  openSettings('profile');
  openPrices({ id: 'steam:1', store: 'steam', title: 'Hades', price: 999 } as Loose);
  assert.ok(state.dealSheet);
  emit('vesper://pc-woke');
  assert.equal(state.locked, true);
  assert.equal(state.dealSheet, null, 'la fiche d’une offre aussi');
  assert.equal(state.settings.mode, null);
  await type('2468');
  assert.equal(state.locked, false);
  lockAfterSleep();
  replies.pc_has_slept = true;
  await tickIdle(Date.now() + 20 * 60000);
  await settle();
  assert.equal(state.locked, false);
  replies.pc_has_slept = false;
});

test('un code déjà oublié depuis un jour n’est plus demandé', async () => {
  codes = { owner: '2468' };
  extra = { owner: { drops_at: Math.floor(Date.now() / 1000) - 5 } };
  applyPlayers(settings());
  assert.equal(hasCode(state.profile), false);
  assert.equal(lockPlayer(), false);
});

test('bouton PS par-dessus un jeu, verrouillé : le code ou le jeu, jamais le menu', async () => {
  codes = { owner: '2468' };
  applyPlayers(settings());
  lockPlayer();
  const over = { title: 'Hades', over_game: true, desktop_overlay: false, page: null };
  emit('vesper://guide-over-game', over);
  assert.equal(state.quickMenu.open, false);
  assert.equal(state.overGame, false, 'le profil ne se voit pas à travers');
  await pad('guide');
  assert.equal(sent('resume_game').length, 1);
  assert.equal(state.locked, true);

  emit('vesper://guide-over-game', over);
  await type('2468');
  assert.equal(state.locked, false);
  assert.equal(state.quickMenu.open, true, 'une fois ouvert, le menu demandé arrive');
  assert.equal(state.quickMenu.resumeTitle, 'Hades');
});

const row = (id: string) => getPlayerRows().find((r) => r.id === id);

test('Profil → Joueurs : mettre, changer et retirer son code', async () => {
  openSettings('profile');
  row('code-set')!.run!();
  await type('2468');
  await type('2460');
  assert.equal(sent('set_player_code').length, 0, 'deux codes différents');
  assert.ok(text('.code-message'));
  await type('2468');
  await type('2468');
  assert.deepEqual(sent('set_player_code'), [{ id: 'owner', current: '', code: '2468' }]);
  assert.equal(isOpen(), false);
  assert.equal(state.settings.mode, 'profile', 'on revient aux Réglages');
  assert.equal(row('code-set'), undefined);

  row('code-change')!.run!();
  await type('1111');
  assert.ok(text('.code-message'), 'l’ancien est vérifié avant le nouveau');
  await type('2468');
  await type('1357');
  await type('1357');
  assert.deepEqual(sent('set_player_code').at(-1), { id: 'owner', current: '2468', code: '1357' });

  row('code-remove')!.run!();
  await type('1357');
  assert.deepEqual(sent('set_player_code').at(-1), { id: 'owner', current: '1357', code: '' });
  assert.ok(row('code-set'));
});

test('le premier joueur retire le code des autres, pas l’inverse', async () => {
  codes = { owner: '2468', 'p-2': '1379' };
  applyPlayers(settings());
  assert.ok(row('code-remove-p-2'));
  active = 'p-2';
  applyPlayers(settings());
  assert.equal(row('code-remove-owner'), undefined);
});

test('changer son nom envoie un joueur que le moteur sait lire', async () => {
  const { saveProfile } = await import('../src/js/state.js');
  codes = { owner: '2468' };
  applyPlayers(settings());
  saveProfile();
  const { player } = sent('save_player').at(-1);
  assert.equal(typeof player.code.digits, 'string');
});

test('supprimer son profil quand le premier joueur a un code : il est demandé', async () => {
  codes = { owner: '2468' };
  active = 'p-2';
  applyPlayers(settings());
  replies.remove_player = () => ((active = 'owner'), settings());
  getPlayerRows().find((r) => r.danger)!.run!();
  document.getElementById('btnConfirmOk')!.click();
  await settle();
  assert.equal(state.locked, true);
});

test('code oublié : Windows répond, ou le code s’en ira dans un jour', async () => {
  codes = { owner: '2468', 'p-2': '1379' };
  applyPlayers(settings());
  lockPlayer({ choose: true });
  await pad('right', 'confirm');
  who().querySelector<HTMLElement>('.code-forgot')!.click();
  assert.match(text('.code-message'), /Aaron/, 'le premier joueur peut le retirer');
  assert.equal(sent('forget_player_code').length, 0);

  await pad('cancel', 'left', 'confirm');
  replies.forget_player_code = () => ((extra = { owner: { drops_at: Math.floor(Date.now() / 1000) + 86400 } }), settings());
  await pad('down', 'down', 'down', 'confirm');
  assert.match(text('.code-message'), /24/);
  assert.equal(state.locked, true);

  replies.forget_player_code = () => ((codes = {}), (extra = {}), settings());
  await pad('confirm');
  assert.equal(state.locked, false);
  assert.equal(isOpen(), false);
});

test('aucune erreur dans l’interface', () => assert.deepEqual(errors, []));
