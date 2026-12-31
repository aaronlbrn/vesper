// Premier démarrage : Vesper invite à créer une clé SteamGridDB, sans rien à taper à la manette
import assert from 'node:assert/strict';
import { after, afterEach, beforeEach, test } from 'node:test';
import { calls, errors, press, replies, settle, state } from './helpers.js';

const { closeSetupWizard, openSetupWizard } = await import('../src/js/setup.js');

after(() => setTimeout(() => process.exit(), 50));

const SAVED = '__VESPER_SECRET_SET__';
const body = () => document.getElementById('setupBody')!;
const chosen = () => body().querySelector('.setup-actions .focused-row')!.textContent;
const called = (cmd: string) => calls.filter((c) => c.cmd === cmd);

async function pad(...actions: string[]) {
  await press(...actions);
  await settle();
}

beforeEach(() => {
  Object.assign(state.globalProfile, { setup_completed: false, tour_completed: true, steamgriddb_api_key: null });
  replies.open_steamgriddb_page = null;
  replies.paste_steamgriddb_key = { global_profile: { steamgriddb_api_key: SAVED } };
  calls.length = 0;
  errors.length = 0;
});

afterEach(() => {
  closeSetupWizard();
  Object.assign(state.globalProfile, { setup_completed: true, steamgriddb_api_key: null });
});

test('après les clips, l’invitation : à quoi sert la clé, et la créer est le premier choix', async () => {
  openSetupWizard('capture');
  await pad('confirm');
  assert.equal(state.setupStep, 'artwork');
  assert.match(body().textContent!, /SteamGridDB/);
  assert.match(body().textContent!, /gratuit/);
  assert.match(body().textContent!, /facultatif/i);
  assert.equal(chosen(), 'Créer ma clé gratuite');
  await pad('cancel');
  assert.equal(state.setupStep, 'capture', 'retour en arrière');
});

test('la page s’ouvre avec la manette en souris, et le retour tombe sur « J’ai copié ma clé »', async () => {
  openSetupWizard('artwork');
  await pad('confirm');
  assert.deepEqual(called('open_steamgriddb_page').map((c) => c.args), [{ withPad: true }]);
  assert.equal(state.setupStep, 'artwork');
  assert.equal(chosen(), 'J’ai copié ma clé');
});

test('la clé copiée est enregistrée, puis l’assistant continue', async () => {
  openSetupWizard('artwork');
  await pad('right', 'confirm');
  assert.equal(called('paste_steamgriddb_key').length, 1);
  assert.equal(state.globalProfile.steamgriddb_api_key, SAVED);
  assert.equal(state.setupStep, 'power');
});

test('clé refusée : le message du moteur, et on reste pour réessayer', async () => {
  replies.paste_steamgriddb_key = () => Promise.reject('Clé refusée');
  openSetupWizard('artwork');
  await pad('right', 'confirm');
  assert.equal(state.setupStep, 'artwork');
  assert.equal(chosen(), 'J’ai copié ma clé');
  assert.equal(state.globalProfile.steamgriddb_api_key, null);
  assert.match(document.body.textContent!, /Clé refusée/);
  replies.paste_steamgriddb_key = { global_profile: { steamgriddb_api_key: SAVED } };
  await pad('confirm');
  assert.equal(state.setupStep, 'power', 'le deuxième essai marche');
  assert.deepEqual(errors.splice(0), ['paste_steamgriddb_key : Clé refusée']);
});

test('pendant la vérification : un double appui ne la relance pas, et « Plus tard » n’est pas rattrapé', async () => {
  let answer: (state: unknown) => void = () => {};
  replies.paste_steamgriddb_key = () => new Promise((resolve) => (answer = resolve));
  openSetupWizard('artwork');
  await pad('right', 'confirm', 'confirm');
  assert.equal(called('paste_steamgriddb_key').length, 1);
  assert.match(body().textContent!, /Vérification/);
  await pad('right', 'confirm');
  assert.equal(state.setupStep, 'power');
  answer({ global_profile: { steamgriddb_api_key: SAVED } });
  await settle();
  assert.equal(state.setupStep, 'power', 'une seule étape à la fois');
  assert.equal(state.globalProfile.steamgriddb_api_key, SAVED, 'la clé est gardée quand même');
});

test('« Plus tard » passe la question sans rien ouvrir', async () => {
  openSetupWizard('artwork');
  await pad('left', 'confirm');
  assert.equal(state.setupStep, 'power');
  assert.deepEqual([...called('open_steamgriddb_page'), ...called('paste_steamgriddb_key')], []);
});

test('clé déjà là : rien n’est demandé', async () => {
  state.globalProfile.steamgriddb_api_key = SAVED;
  openSetupWizard('capture');
  await pad('confirm');
  assert.equal(state.setupStep, 'power');
});

test('aucune erreur dans l’interface', () => assert.deepEqual(errors, []));
