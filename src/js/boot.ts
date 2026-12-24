/* Démarrage : les étoiles paraissent, l'ours s'éveille, le nom apparaît, puis l'accueil */
import { prefersReducedMotion, prefs } from './prefs.js';
import { state } from './state.js';
import { areVesperSoundsMuted } from './theme.js';

const SHOW_MS = 3000;
const LEAVE_MS = 700;

let booting = true;
let ready = false;
let step = 'waiting'; // 'waiting' | 'playing' | 'played'
const atEnd: (() => unknown)[] = [];

const el = () => document.getElementById('boot');
export const isBooting = () => booting;

export function afterBoot(run: () => unknown) {
  if (booting) atEnd.push(run);
  else run();
}

export function endBoot(now = false) {
  if (!booting) return;
  booting = false;
  if (now) el()!.remove();
  else {
    el()!.classList.add('leaving');
    if (!prefersReducedMotion()) {
      const stage = document.querySelector<HTMLElement>('.tv-stage');
      const backdrop = document.querySelector<HTMLElement>('.backdrop');
      if (stage) stage.classList.add('stage-arriving');
      if (backdrop) backdrop.classList.add('backdrop-arriving');
      const clear = setTimeout(() => {
        if (stage) stage.classList.remove('stage-arriving');
        if (backdrop) backdrop.classList.remove('backdrop-arriving');
      }, LEAVE_MS);
      if (clear && typeof clear.unref === 'function') clear.unref();
    }
    setTimeout(() => el()!.remove(), LEAVE_MS);
  }
  atEnd.forEach((run) => run());
}

function play() {
  if (step !== 'waiting' || !booting) return;
  step = 'playing';
  el()!.classList.add('playing');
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

/** Teinte subtile du ciel de démarrage selon l'heure réelle et la saison */
export function bootSkyTone(now = new Date()) {
  const hour = now.getHours();
  if (hour >= 5 && hour < 9) return 'dawn';
  if (hour >= 9 && hour < 18) return 'day';
  if (hour >= 18 && hour < 22) return 'dusk';
  return 'night';
}

export function startBoot() {
  const node = el();
  if (node) {
    const now = new Date();
    node.dataset.sky = bootSkyTone(now);
    const month = now.getMonth();
    if (month === 11 || month === 0 || month === 1) node.dataset.season = 'winter';
  }
  if (!prefs.boot || prefersReducedMotion()) {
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
