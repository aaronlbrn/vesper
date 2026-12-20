/* Musique d'ambiance de l'accueil : des accords très lents, jamais deux fois dans le même ordre */
import { isBooting } from './boot.js';
import { refreshMusic } from './music.js';
import { prefs } from './prefs.js';
import { state } from './state.js';
import { areVesperSoundsMuted } from './theme.js';

const CHECK_MS = 1500;
const CHORD_S = 15;
const FADE_S = 3;
const LEVEL = 0.12;

// Ré majeur, comme les sons des menus : rien ne sonne faux par-dessus
const CHORDS = [
  [73.42, 146.83, 220, 329.63, 369.99],
  [61.74, 123.47, 185, 293.66, 440],
  [98, 146.83, 246.94, 293.66, 440],
  [110, 164.81, 220, 293.66, 329.63],
  [82.41, 123.47, 196, 293.66, 369.99]
];
const SPARKS = [587.33, 659.25, 880, 987.77, 1174.66];

let engine = null;
let wanted = false;
let lastMusicCheck = 0;

export function makeEngine(ctx, level = 0) {
  const master = ctx.createGain();
  master.gain.value = level;
  master.connect(ctx.destination);
  const warm = ctx.createBiquadFilter();
  warm.type = 'lowpass';
  warm.frequency.value = 950;
  warm.Q.value = 0.3;
  // Le filtre s'ouvre et se ferme comme une respiration
  const breath = ctx.createOscillator();
  const depth = ctx.createGain();
  breath.frequency.value = 0.045;
  depth.gain.value = 380;
  breath.connect(depth).connect(warm.frequency);
  breath.start();
  const room = window.VesperSounds.makeRoom(ctx, 4.5);
  const wet = ctx.createGain();
  wet.gain.value = 0.9;
  warm.connect(master);
  warm.connect(room).connect(wet).connect(master);
  return { ctx, master, warm, room, next: 0, chord: 0, timer: null };
}

function note({ ctx }, to, type, frequency, at, rise, length, volume, pan) {
  const osc = ctx.createOscillator();
  osc.type = type;
  osc.frequency.value = frequency;
  const gain = ctx.createGain();
  gain.gain.setValueAtTime(0, at);
  gain.gain.linearRampToValueAtTime(volume, at + rise);
  gain.gain.linearRampToValueAtTime(0, at + length);
  const side = ctx.createStereoPanner();
  side.pan.value = pan;
  osc.connect(gain).connect(side).connect(to);
  osc.start(at);
  osc.stop(at + length + 0.05);
  osc.onended = () => side.disconnect();
}

/** Écrit les accords jusqu'à ce moment, en secondes */
export function compose(e, until) {
  while (e.next < until) {
    const at = Math.max(e.next, e.ctx.currentTime + 0.1);
    CHORDS[e.chord].forEach((f, i) => {
      const volume = [0.3, 0.2, 0.13, 0.08, 0.06][i];
      const pan = [0, -0.35, 0.35, -0.6, 0.6][i];
      // Le tout premier accord arrive plus vite, sinon l'accueil semble muet
      const rise = e.next ? 0.4 : 0.15;
      note(e, e.warm, 'triangle', f * 0.9985, at, CHORD_S * rise, CHORD_S * 1.35, volume, pan);
      note(e, e.warm, 'sine', f * 1.0015, at, CHORD_S * (rise + 0.05), CHORD_S * 1.3, volume, -pan);
    });
    for (let i = 0; i < 2; i++) {
      const f = SPARKS[Math.floor(Math.random() * SPARKS.length)];
      note(e, e.room, 'sine', f, at + 2 + Math.random() * (CHORD_S - 4), 0.9, 4, 0.022, Math.random() * 1.4 - 0.7);
    }
    e.chord = (e.chord + 1 + Math.floor(Math.random() * (CHORDS.length - 1))) % CHORDS.length;
    e.next = at + CHORD_S;
  }
}

function fade({ ctx, master }, level, seconds) {
  const now = ctx.currentTime;
  master.gain.cancelScheduledValues(now);
  master.gain.setValueAtTime(master.gain.value, now);
  master.gain.linearRampToValueAtTime(level, now + seconds);
}

/** Rien d'autre ne se joue, et quelqu'un regarde l'accueil */
export function ambienceFits() {
  return (
    prefs.ambience &&
    !areVesperSoundsMuted() &&
    !state.night &&
    !isBooting() &&
    !document.hidden &&
    document.hasFocus() &&
    !state.overGame &&
    !state.launching &&
    !state.viewer &&
    !state.quickMenu.resumeTitle &&
    !(state.music.now && state.music.now.playing) &&
    !document.getElementById('restScreen').classList.contains('deep')
  );
}

export function checkAmbience() {
  // Spotify peut démarrer ailleurs que dans Vesper
  if (prefs.ambience && !document.hidden && document.hasFocus() && Date.now() - lastMusicCheck > 5000) {
    lastMusicCheck = Date.now();
    refreshMusic();
  }
  const fits = ambienceFits();
  if (fits === wanted) return;
  wanted = fits;
  try {
    if (fits) {
      engine = makeEngine(new AudioContext({ latencyHint: 'playback' }));
      const mine = engine;
      const ahead = () => compose(mine, mine.ctx.currentTime + 4);
      ahead();
      engine.timer = setInterval(ahead, 2000);
      fade(engine, LEVEL, FADE_S);
    } else if (engine) {
      // Vite pour un jeu ou une musique, sans coupure sèche ; la sortie audio est rendue à Windows
      const used = engine;
      engine = null;
      clearInterval(used.timer);
      fade(used, 0, 0.6);
      setTimeout(() => used.ctx.close().catch(() => {}), 900);
    }
  } catch (_) {
    // Pas de sortie audio
  }
}

export function startAmbience() {
  setInterval(checkAmbience, CHECK_MS);
  window.addEventListener('blur', checkAmbience);
}
