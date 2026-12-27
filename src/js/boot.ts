/* Démarrage : les étoiles paraissent, l'ours s'éveille, le nom apparaît, puis l'accueil */
import { invokeBackend } from './backend.js';
import { openBootSky } from './boot-planets.js';
import { prefersReducedMotion, prefs } from './prefs.js';
import { hasTauri, state } from './state.js';
import { areVesperSoundsMuted } from './theme.js';
import type { BootSky } from './boot-planets.js';

const SHOWS = {
  full: { ms: 3000, leave: 700, sound: 'boot' },
  short: { ms: 1000, leave: 400, sound: 'bootShort' }
};
const UNFOCUSED_MS = 1500; // visible sans avoir la main : au-delà, l'écran vide passerait pour une panne

let booting = true;
let ready = false;
let step: 'waiting' | 'playing' | 'played' = 'waiting';
let replay = false; // rejouée depuis les Réglages
let show = SHOWS.full;
let timer: ReturnType<typeof setTimeout> | null = null;
let node: HTMLElement | null = null; // gardé : retiré de la page après le démarrage, il y revient pour être rejoué
let sky: BootSky | null = null;
const atEnd: (() => unknown)[] = [];

const el = () => (node = node || document.getElementById('boot'));
export const isBooting = () => booting;
/** Les mêmes étoiles, pour un autre écran */
export const bootStars = () => el()?.querySelector('.boot-stars')?.cloneNode(true) as SVGElement | undefined;

export function afterBoot(run: () => unknown) {
  if (booting) atEnd.push(run);
  else run();
}

/** L'accueil arrive pendant que le démarrage s'efface */
function arrive() {
  const stage = document.querySelector<HTMLElement>('.tv-stage');
  const backdrop = document.querySelector<HTMLElement>('.backdrop');
  if (stage) stage.classList.add('stage-arriving');
  if (backdrop) backdrop.classList.add('backdrop-arriving');
  const clear = setTimeout(() => {
    if (stage) stage.classList.remove('stage-arriving');
    if (backdrop) backdrop.classList.remove('backdrop-arriving');
  }, SHOWS.full.leave);
  if (clear && typeof clear.unref === 'function') clear.unref();
}

/** Vos derniers jeux terminés, en planètes. La version courte n'a pas le temps de les montrer */
function openSky() {
  sky?.close();
  sky = show === SHOWS.full && el() ? openBootSky(el()!) : null;
}

function remove() {
  sky?.close();
  sky = null;
  el()?.remove();
}

export function endBoot(now = false) {
  if (!booting) return;
  booting = false;
  clearTimeout(timer!);
  if (replay && step === 'playing') window.VesperSounds.hush();
  const target = el();
  if (target) {
    if (now) remove();
    else {
      target.classList.add('leaving');
      if (!replay && !prefersReducedMotion()) arrive();
      timer = setTimeout(remove, show.leave);
    }
  }
  atEnd.splice(0).forEach((run) => run());
}

function areSoundsOff() {
  try {
    if (localStorage.getItem('vesper.muted')) return true;
  } catch (_) {}
  return areVesperSoundsMuted() || Boolean(state.night);
}

function play(withSound = true) {
  if (step !== 'waiting' || !booting) return;
  step = 'playing';
  el()!.classList.add('playing');
  sky?.play();
  if (withSound && prefs.boot_sound && !areSoundsOff()) window.VesperSounds.play(show.sound);
  timer = setTimeout(() => {
    step = 'played';
    if (ready) endBoot();
  }, show.ms);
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

function dress() {
  const now = new Date();
  const length = prefs.boot_style === 'short' ? 'short' : 'full';
  show = SHOWS[length];
  const target = el();
  if (!target) return;
  target.dataset.length = length;
  target.dataset.sky = bootSkyTone(now);
  if ([11, 0, 1].includes(now.getMonth())) target.dataset.season = 'winter';
}

/** Lancée cachée avec Windows, la page se croit visible : seule la fenêtre le sait */
async function isWindowShown() {
  const api = window.__TAURI__ && window.__TAURI__.window;
  if (!api) return true;
  try {
    const win = api.getCurrentWindow();
    return (await win.isVisible()) && !(await win.isMinimized());
  } catch (_) {
    return false;
  }
}

/** Les sons sont fabriqués avant le premier appui. Cachée, la fenêtre n'ouvre pas de sortie audio */
function warmSounds() {
  if (document.hidden || !document.hasFocus()) window.addEventListener('focus', warmSounds, { once: true });
  else if (!areSoundsOff()) window.VesperSounds.warm();
}

export function startBoot() {
  dress();
  if (!prefs.boot || prefersReducedMotion()) {
    endBoot(true);
    warmSounds();
    return;
  }
  openSky();
  // Lancé avec Windows, Vesper attend près de l'horloge : l'animation attend avec lui
  let unfocused: ReturnType<typeof setTimeout> | null = null;
  const look = () => {
    if (step !== 'waiting' || document.hidden) return;
    if (document.hasFocus()) play();
    else if (!unfocused) {
      unfocused = setTimeout(async () => {
        const shown = !document.hidden && (await isWindowShown());
        unfocused = null;
        if (shown) play(document.hasFocus());
      }, UNFOCUSED_MS);
    }
  };
  const begin = () => {
    look();
    window.addEventListener('focus', look);
    window.addEventListener('resize', look); // ouverte en plein écran sans avoir la main
    document.addEventListener('visibilitychange', look);
  };
  // Derrière l'écran d'attente, l'animation se jouerait sans être vue
  if (hasTauri) invokeBackend('until_uncovered').catch(() => {}).then(begin);
  else begin();
  warmSounds();
}

/** Rejoue le démarrage choisi par-dessus l'écran ouvert ; n'importe quel bouton, touche ou clic le coupe.
    Renvoie faux s'il n'y a rien à montrer : les animations réduites n'ont pas de démarrage */
export function previewBoot() {
  if (booting || prefersReducedMotion() || !el()) return false;
  clearTimeout(timer!);
  dress();
  node!.classList.remove('playing', 'leaving');
  document.body.prepend(node!);
  openSky();
  void node!.offsetWidth;
  booting = true;
  replay = true;
  step = 'waiting';
  play();
  return true;
}
