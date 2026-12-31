// L'allumage : du bouton du PC à l'accueil, seulement si on l'a choisi
import assert from 'node:assert/strict';
import { after, beforeEach, test } from 'node:test';
import { calls, errors, press, replies, settle, state } from './helpers.js';
const { openSetupWizard } = await import('../src/js/setup.js');
const { activateSettingsRow, closeSettings, openSettings, openSettingsPage } = await import('../src/js/settings.js');
const { getSettingsPages } = await import('../src/js/settings-global.js');
const { powerOnMode, setPowerOnMode } = await import('../src/js/power-on.js');

after(() => setTimeout(() => process.exit(), 50));

/** Appuie, puis laisse Vesper écrire et relire l'état de Windows */
async function pad(...actions: string[]) {
  await press(...actions);
  await settle();
}
const $ = (id: string) => document.getElementById(id);
const last = (cmd: string) => calls.findLast((c) => c.cmd === cmd)?.args;
const screen = (id: string, extra?: object) => ({ id, name: id, label: id, is_active: true, current_width: 3840, current_height: 2160, current_hz: 60, resolutions: ['3840x2160'], refresh_rates: [60], ...extra });
const TWO = [screen('Dell', { is_primary: true }), screen('LG TV')];
const signIn = (extra?: object) => ({ automatic: false, wrong_account: null, hello_only: true, at_once: false, queued: false, ...extra });

beforeEach(() => {
  closeSettings();
  Object.assign(state.globalProfile, { setup_completed: false, tour_completed: true, desktop_only: false, handheld_mode: false });
  setPowerOnMode('off');
  state.signIn = signIn({ hello_only: false });
  replies.sign_in_state = signIn();
  replies.save_global_profile = null;
  replies.activate_tv_mode = { tv_mode_active: true, notes: [] } as never;
  calls.length = 0;
  errors.length = 0;
});

async function reachPower(displays = TWO) {
  replies.refresh_hardware = { displays, audio_outputs: [], xinput_controllers: 1 };
  state.hardware.displays = displays as never;
  state.tvStatus = { tv_mode_active: false, notes: [] } as never;
  openSetupWizard('tv');
  await settle();
  await pad('confirm');
  if (displays.length > 1) await pad('confirm'); // « Passer sur la télé »
  await pad('confirm');
  while (['edges', 'reading', 'capture'].includes(state.setupStep)) await pad('confirm');
  assert.equal(state.setupStep, 'artwork');
  await pad('left', 'confirm'); // « Plus tard »
  assert.equal(state.setupStep, 'power');
}

test('au départ : « Oui » ouvre Vesper sur la télé, puis montre comment se passer du mot de passe', async () => {
  await reachPower();
  assert.match($('setupBody')!.textContent, /Ctrl \+ Alt \+ B/, 'dit comment revenir au bureau');
  await pad('left', 'confirm');
  const { profile } = last('save_global_profile');
  assert.deepEqual([profile.start_with_windows, profile.start_in_foreground, profile.start_on_tv], [true, true, true]);
  assert.equal(state.setupStep, 'signin');
  assert.match($('setupBody')!.textContent, /Toute personne qui allume ce PC/, 'le risque est dit');
  // « Plus tard » est déjà choisi
  await pad('confirm');
  assert.equal(state.setupOpen, false);
  assert.equal(state.globalProfile.setup_completed, true);
  assert.equal(last('open_sign_in'), undefined);
});

test('au départ : un seul écran, Vesper s’ouvre dessus ; sans mot de passe à demander, rien de plus', async () => {
  replies.sign_in_state = signIn({ automatic: true });
  await reachPower([screen('LG TV', { is_primary: true })]);
  assert.doesNotMatch($('setupBody')!.textContent, /Ctrl/);
  await pad('left', 'confirm');
  assert.equal(powerOnMode(), 'here');
  assert.equal(state.setupOpen, false);
});

test('au départ : Windows refuse, la question reste et rien n’est noté comme fait', async () => {
  await reachPower();
  replies.save_global_profile = () => Promise.reject('refusé');
  await pad('left', 'confirm');
  assert.equal(state.setupStep, 'power');
  assert.equal(powerOnMode(), 'off');
});

test('réglages : le guide ouvre les fenêtres de Windows et suit ce qui est fait', async () => {
  state.globalProfile.setup_completed = true;
  openSetupWizard('signin');
  await settle();
  const badges = () => [...document.querySelectorAll<HTMLElement>('.setup-badge')].map((b) => b.textContent);
  assert.deepEqual(badges(), ['À faire', 'À faire']);
  await pad('down', 'confirm');
  assert.deepEqual(last('open_sign_in'), { step: 'options' });
  await pad('down', 'confirm');
  assert.deepEqual(last('open_sign_in'), { step: 'accounts' });

  replies.sign_in_state = signIn({ automatic: true, hello_only: false });
  window.dispatchEvent(new window.Event('focus'));
  await settle();
  assert.deepEqual(badges(), ['Fait', 'Fait']);
  await pad('up', 'up', 'confirm');
  assert.equal(state.setupOpen, false);
  assert.equal(state.tour.open, false);
});

test('réglages : Windows a retenu un autre compte, le guide le dit et l’étape reste à faire', async () => {
  state.globalProfile.setup_completed = true;
  replies.sign_in_state = signIn({ hello_only: false, wrong_account: 'Invité' });
  openSetupWizard('signin');
  await settle();
  const accounts = () => [...document.querySelectorAll<HTMLElement>('#setupBody .pick-option')][1].textContent;
  assert.match(accounts(), /« Invité »/);
  assert.match(accounts(), /double/);
  assert.match(accounts(), /À faire/);
  replies.sign_in_state = signIn({ hello_only: false, automatic: true });
  window.dispatchEvent(new window.Event('focus'));
  await settle();
  assert.match(accounts(), /Fait/);
  assert.match(accounts(), /pas le code PIN/);
});

test('réglages : le guide dit si Windows redemande la connexion au réveil', async () => {
  state.globalProfile.setup_completed = true;
  replies.sign_in_state = signIn({ asks_on_waking: true });
  openSetupWizard('signin');
  await settle();
  const wake = () => [...document.querySelectorAll<HTMLElement>('#setupBody .pick-option')].find((el) => /veille/i.test(el.textContent))!.textContent;
  assert.match(wake(), /À faire/);
  assert.match(wake(), /clavier/, 'dit pourquoi');
  assert.match(wake(), /sans mot de passe/i, 'dit le risque');
  replies.sign_in_state = signIn({ asks_on_waking: false });
  window.dispatchEvent(new window.Event('focus'));
  await settle();
  assert.match(wake(), /Fait/);
});

test('réglages : un seul choix pour l’allumage, éteint par défaut', async () => {
  state.hardware.displays = TWO as never;
  openSettings('global');
  openSettingsPage('launch');
  const rows = () => getSettingsPages().find((page) => page.id === 'launch')!.rows;
  const row = (id: string) => rows().findIndex((r) => r.id === id);
  const powerOn = () => rows()[row('power_on')];
  assert.equal(powerOn().value, 'off');
  assert.deepEqual(powerOn().options!.map((o) => o.value), ['off', 'tray', 'here', 'tv']);
  assert.equal(row('at_once'), -1, 'rien à accélérer');
  for (const mode of ['tray', 'here', 'tv', 'off']) {
    powerOn().set!(mode);
    assert.equal(powerOnMode(), mode);
  }
  powerOn().set!('here');
  assert.equal(row('at_once'), -1, 'Vesper n’attend déjà plus');
  state.signIn = signIn({ queued: true });
  replies.sign_in_state = signIn({ queued: true, at_once: true });
  await activateSettingsRow(row('at_once'));
  assert.deepEqual(last('set_opens_at_once'), { enabled: true });
  assert.equal(rows()[row('at_once')].value, true);

  state.globalProfile.desktop_only = true;
  assert.deepEqual(powerOn().options!.map((o) => o.value), ['off', 'tray', 'here'], 'pas de télé, pas de choix télé');
});

test('réglages : ne plus demander le mot de passe au réveil, après avoir dit le risque', async () => {
  state.globalProfile.setup_completed = true;
  const wake = () => getSettingsPages().find((page) => page.id === 'launch')!.rows.findIndex((r) => r.id === 'wake_password');
  const value = () => getSettingsPages().find((page) => page.id === 'launch')!.rows[wake()].value;
  openSettings('global');
  openSettingsPage('launch');
  assert.equal(wake(), -1, 'inconnu : rien à promettre');
  state.signIn = signIn({ asks_on_waking: true });
  assert.equal(value(), true);

  await activateSettingsRow(wake());
  assert.equal(state.confirmModal.open, true);
  assert.match(state.confirmModal.message!, /Toute personne/);
  await pad('back');
  assert.equal(last('set_asks_on_waking'), undefined, 'annuler ne change rien');

  replies.set_asks_on_waking = () => Promise.reject('refusé');
  replies.sign_in_state = signIn({ asks_on_waking: true });
  await activateSettingsRow(wake());
  await pad('right', 'confirm');
  assert.equal(value(), true, 'refusé par Windows : le mot de passe reste');

  replies.set_asks_on_waking = null;
  replies.sign_in_state = signIn({ asks_on_waking: false });
  await activateSettingsRow(wake());
  await pad('right', 'confirm');
  assert.deepEqual(last('set_asks_on_waking'), { enabled: false });
  assert.equal(value(), false);

  replies.sign_in_state = signIn({ asks_on_waking: true });
  await activateSettingsRow(wake());
  await settle();
  assert.deepEqual(last('set_asks_on_waking'), { enabled: true }, 'le remettre ne pose pas de question');
  assert.equal(value(), true);
});
