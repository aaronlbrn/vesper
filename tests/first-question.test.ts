// La première question : sur quoi va-t-on jouer ? Rien d'autre n'est demandé avant, ni rien d'inutile après
import assert from 'node:assert/strict';
import { after, beforeEach, test } from 'node:test';
import { calls, errors, press, replies, settle, state } from './helpers.js';
const { closeSetupWizard, openSetupWizard, setupAction } = await import('../src/js/setup.js');
const { dispatchControllerAction } = await import('../src/js/controller.js');

after(() => setTimeout(() => process.exit(), 50));

const TV = { id: 'LG', name: 'LG TV', label: 'LG TV', is_active: true, current_width: 3840, current_height: 2160, current_hz: 60, resolutions: ['3840x2160'], refresh_rates: [60] };
const body = () => document.getElementById('setupBody')!;
const titles = () => [...body().querySelectorAll<HTMLElement>('.set-label')].map((el) => el.firstChild!.textContent);
const chosen = () => body().querySelector('.focused-row .set-label')!.firstChild!.textContent;
const usage = () => [state.globalProfile.desktop_only, state.globalProfile.handheld_mode, state.globalProfile.desktop_launch_mode];

async function pad(...actions: string[]) {
  await press(...actions);
  await settle();
}

/** Au clavier : aucune manette ne se fait connaître */
async function keys(...actions: string[]) {
  for (const action of actions) setupAction(action);
  await settle();
}

beforeEach(async () => {
  closeSetupWizard();
  await settle();
  Object.assign(state.globalProfile, { setup_completed: false, tour_completed: true, desktop_only: false, handheld_mode: false, desktop_launch_mode: 'ask' });
  Object.assign(state.hardware, { displays: [TV], xinput_controllers: 1 });
  replies.refresh_hardware = { displays: [TV], audio_outputs: [], xinput_controllers: 1 };
  state.detectedPadBrand = null;
  state.tvStatus = { tv_mode_active: false, notes: [] } as never;
  calls.length = 0;
  errors.length = 0;
});

test('elle vient en premier : PC Bureau, Console portable, Télé, et la télé est déjà choisie', () => {
  openSetupWizard();
  assert.match(body().textContent!, /Comment allez-vous jouer/);
  assert.deepEqual(titles(), ['PC Bureau', 'Console portable', 'Télé']);
  assert.equal(chosen(), 'Télé');
  assert.equal(document.getElementById('btnSetupBack'), null, 'rien avant elle');
});

test('Télé : la suite cherche la télé, sans reproposer de s’en passer', async () => {
  openSetupWizard();
  await pad('confirm');
  assert.match(body().textContent!, /Cette télé est-elle la bonne/);
  assert.doesNotMatch(body().textContent!, /pas de télé/);
  assert.deepEqual(usage(), [false, false, 'ask']);
});

test('PC Bureau : aucune question sur la télé, jusqu’au bout', async () => {
  openSetupWizard();
  await pad('down', 'confirm');
  assert.equal(state.setupStep, 'reading');
  for (let i = 0; i < 5 && state.setupOpen; i++) await pad('confirm');
  assert.equal(state.setupOpen, false);
  assert.deepEqual(usage(), [true, false, 'desktop']);
  assert.equal(calls.some((c) => c.cmd === 'activate_tv_mode'), false);
});

test('Console portable : sa manette est intégrée, Vesper n’en attend pas', async () => {
  state.hardware.xinput_controllers = 0;
  openSetupWizard();
  await keys('up', 'confirm');
  assert.equal(state.setupStep, 'reading');
  assert.deepEqual(usage(), [false, true, 'desktop']);
});

test('sans manette : elle est attendue après la réponse, puis la suite est celle du choix', async () => {
  for (const [moves, next] of [[['confirm'], 'tv'], [['down', 'confirm'], 'reading']] as const) {
    state.hardware.xinput_controllers = 0;
    state.detectedPadBrand = null;
    openSetupWizard();
    await keys(...moves);
    assert.equal(state.setupStep, 'pad');
    dispatchControllerAction('connected', 'xbox');
    assert.equal(state.setupStep, next);
    await pad('cancel');
    assert.equal(state.setupStep, 'mode', 'retour à la question, pas à l’attente');
    closeSetupWizard();
  }
});

test('« Continuer sans manette » suit aussi le choix', async () => {
  state.hardware.xinput_controllers = 0;
  openSetupWizard();
  await keys('down', 'confirm');
  assert.equal(state.setupStep, 'pad');
  await keys('down', 'confirm');
  assert.equal(state.setupStep, 'reading');
});

test('l’appui qui présente la manette ne répond pas à la question', async () => {
  state.hardware.xinput_controllers = 0;
  openSetupWizard();
  dispatchControllerAction('confirm', 'playstation');
  await settle();
  assert.equal(state.setupStep, 'mode');
  dispatchControllerAction('confirm', 'playstation');
  await settle();
  assert.equal(state.setupStep, 'tv', 'l’appui suivant, si');
});

test('changer d’avis ne garde rien du premier choix', async () => {
  openSetupWizard();
  await pad('down', 'confirm');
  await pad('cancel');
  assert.equal(state.setupStep, 'mode');
  assert.equal(chosen(), 'PC Bureau', 'on repart de sa réponse');
  assert.deepEqual(usage(), [false, false, 'ask']);
  await pad('up', 'confirm');
  assert.equal(state.setupStep, 'tv');
  assert.deepEqual(usage(), [false, false, 'ask']);
});

test('assistant refait : le mode actuel est choisi, et repartir ne change rien', async () => {
  Object.assign(state.globalProfile, { setup_completed: true, handheld_mode: true, desktop_launch_mode: 'desktop' });
  openSetupWizard();
  assert.equal(chosen(), 'Console portable');
  assert.match(body().querySelector('.focused-row')!.textContent!, /Sélectionné/);
  await pad('down', 'confirm');
  assert.equal(state.setupStep, 'tv');
  await pad('cancel');
  await pad('cancel');
  assert.equal(state.setupOpen, false);
  assert.deepEqual(usage(), [false, true, 'desktop']);
  assert.equal(calls.some((c) => c.cmd === 'save_global_profile'), false);
});

test('de la console portable à la télé : Vesper redemande où lancer les jeux', async () => {
  Object.assign(state.globalProfile, { setup_completed: true, handheld_mode: true, desktop_launch_mode: 'desktop' });
  openSetupWizard();
  await pad('down', 'confirm');
  await pad('confirm');
  assert.deepEqual(usage(), [false, false, 'ask']);
  await pad('cancel');
  await pad('cancel');
  assert.equal(state.setupStep, 'mode');
  assert.deepEqual(usage(), [false, false, 'ask'], 'déjà enregistré : l’écran dit comme le disque');
});
