import { after, afterEach, test } from 'node:test';
import assert from 'node:assert/strict';
import { calls, emit, press, replies, settle, state } from './helpers.js';

after(() => setTimeout(() => process.exit(), 50));

const $ = (id: string) => document.getElementById(id);
const { refreshBattery, batteryText } = await import('../src/js/controller-help.js');

const OUTPUTS = [
  { id: 'amp', name: 'DENON-AVR', current: false },
  { id: 'enceintes', name: 'Haut-parleurs', current: true }
];
const LATE = { ok: false, message: 'Le son n’est pas passé sur la télé', choose: true };

afterEach(async () => {
  if (state.launchModeModal.open) await press('cancel');
  state.tvStatus.tv_mode_active = false;
  state.tvStatus.active_game_title = null;
  state.globalProfile.audio_device_id = 'tv_auto';
  state.padBattery = null;
  delete replies.pad_battery;
  delete replies.sound_mixer;
});

test('une manette Xbox ne donne que quatre niveaux : on lit un mot, jamais un faux pourcentage', async () => {
  for (const [percent, word] of [[100, 'pleine'], [60, 'moyenne'], [20, 'faible'], [5, 'presque vide']] as [number, string][]) {
    replies.pad_battery = { percent, charging: false, rough: true };
    await refreshBattery();
    assert.equal(batteryText(state.padBattery as never), word);
    assert.equal($('padBattery')!.hidden, false);
    assert.equal($('padBattery')!.querySelector<HTMLElement>('span')!.textContent, '');
    assert.equal($('padBattery')!.title, `Batterie de la manette : ${word}`);
    assert.equal($('padBattery')!.classList.contains('low'), percent <= 20);
  }
  replies.pad_battery = { percent: 80, charging: false, rough: false };
  await refreshBattery();
  assert.equal(batteryText(state.padBattery as never), '80\u00a0%');
  assert.equal($('padBattery')!.querySelector<HTMLElement>('span')!.textContent, '80\u00a0%');
});

test('la batterie faible d’une manette Xbox est annoncée sans pourcentage', async () => {
  replies.pad_battery = { percent: 20, charging: false, rough: true };
  await refreshBattery();
  const told = document.querySelector<HTMLElement>('.toast, .notif')?.textContent || document.body.textContent;
  assert.match(told, /Rechargez-la ou changez ses piles/);
  assert.doesNotMatch(told, /20\s%/);
});

test('le son de la télé est introuvable : Vesper demande où il doit sortir, et le garde', async () => {
  replies.sound_mixer = { outputs: OUTPUTS, sessions: [] };
  state.tvStatus.tv_mode_active = true;
  emit('vesper://tv-audio', LATE);
  await settle();
  assert.equal(state.launchModeModal.open, true);
  assert.match($('launchModeModalBody')!.textContent, /D’où doit sortir le son de la télé/);
  assert.equal($('launchModeModalBody')!.querySelectorAll<HTMLElement>('[data-launch-choice]').length, 2);

  calls.length = 0;
  await press('confirm');
  await settle();
  assert.equal(state.launchModeModal.open, false);
  const saved = calls.find((c) => c.cmd === 'save_global_profile');
  assert.equal(saved!.args.profile.audio_device_id, 'amp');
});

test('pendant un jeu, la question du son ne coupe rien', async () => {
  replies.sound_mixer = { outputs: OUTPUTS, sessions: [] };
  state.tvStatus.tv_mode_active = true;
  state.tvStatus.active_game_title = 'Jeu 2';
  emit('vesper://tv-audio', LATE);
  await settle();
  assert.equal(state.launchModeModal.open, false);
});

test('l’enregistrement échoue : l’ancien choix de sortie revient', async () => {
  replies.sound_mixer = { outputs: OUTPUTS, sessions: [] };
  state.tvStatus.tv_mode_active = true;
  emit('vesper://tv-audio', LATE);
  await settle();
  const save = replies.save_global_profile;
  replies.save_global_profile = () => Promise.reject('disque plein');
  await press('confirm');
  await settle();
  replies.save_global_profile = save;
  assert.equal(state.globalProfile.audio_device_id, 'tv_auto');
});
