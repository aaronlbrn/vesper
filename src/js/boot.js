/* Démarrage : les étoiles paraissent, l'ours s'éveille, le nom apparaît, puis l'accueil */
import { prefs } from './prefs.js';
import { state } from './state.js';
import { areVesperSoundsMuted } from './theme.js';

const SHOW_MS = 3000;
const LEAVE_MS = 700;

let booting = true;
let ready = false;
let step = 'waiting'; // 'waiting' | 'playing' | 'played'
const atEnd = [];

const el = () => document.getElementById('boot');
export const isBooting = () => booting;

export function afterBoot(run) {
  if (booting) atEnd.push(run);
  else run();
}

export function endBoot(now = false) {
  if (!booting) return;
  booting = false;
  if (now) el().remove();
  else {
    el().classList.add('leaving');
    setTimeout(() => el().remove(), LEAVE_MS);
  }
  atEnd.forEach((run) => run());
}

function play() {
  if (step !== 'waiting' || !booting) return;
  step = 'playing';
  el().classList.add('playing');
  let mutedPref = false;
  try {
    mutedPref = Boolean(localStorage.getItem('vesper.muted'));
  } catch (_) {}
  if (!areVesperSoundsMuted() && !mutedPref && !state.night) window.VesperSounds.play('boot');
  setTimeout(() => {
    step = 'played';
    if (ready) endBoot();
  }, SHOW_MS);
}

/** L'accueil est prêt derrière */
export function bootReady() {
  ready = true;
  if (step === 'played') endBoot();
}

export function startBoot() {
  const reduced = window.matchMedia && window.matchMedia('(prefers-reduced-motion: reduce)').matches;
  if (!prefs.boot || reduced) {
    endBoot(true);
    return;
  }
  // Lancé avec Windows, Vesper attend près de l'horloge : l'animation attend avec lui
  const look = () => {
    if (!document.hidden && document.hasFocus()) play();
  };
  look();
  window.addEventListener('focus', look);
  document.addEventListener('visibilitychange', look);
}
