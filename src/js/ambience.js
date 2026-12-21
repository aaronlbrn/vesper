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
const DUCK_LEVEL = 0.015;
const THEME_VOLUME = 0.38;
const THEME_FADE_IN_MS = 800;
const THEME_FADE_OUT_MS = 350;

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
let ducked = false;
let lastMusicCheck = 0;
let gameTheme = null;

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

export function setAmbienceDucked(on) {
  const next = Boolean(on);
  ducked = next;
  if (!engine) return;
  try {
    fade(engine, next ? DUCK_LEVEL : LEVEL, next ? 0.45 : 0.9);
  } catch (_) {}
}

function fadeAudioVolume(entry, target, durationMs, onDone) {
  if (entry.fadeTimer) {
    clearInterval(entry.fadeTimer);
    entry.fadeTimer = null;
  }
  const { audio } = entry;
  const startVol = typeof audio.volume === 'number' && Number.isFinite(audio.volume) ? audio.volume : 0;
  if (durationMs <= 0) {
    try {
      audio.volume = Math.max(0, Math.min(1, target));
    } catch (_) {}
    if (onDone) onDone();
    return;
  }
  const startAt = Date.now();
  const stepMs = 25;
  entry.fadeTimer = setInterval(() => {
    const progress = Math.min(1, (Date.now() - startAt) / durationMs);
    const vol = startVol + (target - startVol) * progress;
    try {
      audio.volume = Math.max(0, Math.min(1, vol));
    } catch (_) {}
    if (progress >= 1) {
      clearInterval(entry.fadeTimer);
      entry.fadeTimer = null;
      if (onDone) onDone();
    }
  }, stepMs);
  if (entry.fadeTimer && typeof entry.fadeTimer.unref === 'function') entry.fadeTimer.unref();
}

function disposeGameTheme(entry) {
  if (!entry) return;
  if (entry.fadeTimer) {
    clearInterval(entry.fadeTimer);
    entry.fadeTimer = null;
  }
  try {
    entry.audio.pause();
  } catch (_) {}
  try {
    entry.audio.removeAttribute('src');
    entry.audio.src = '';
    if (typeof entry.audio.load === 'function') entry.audio.load();
  } catch (_) {}
}

function gameThemeBlocked() {
  const restEl = typeof document !== 'undefined' ? document.getElementById('restScreen') : null;
  return (
    (typeof document !== 'undefined' && document.hidden) ||
    areVesperSoundsMuted() ||
    Boolean(state.night) ||
    Boolean(state.launching) ||
    Boolean(state.overGame) ||
    Boolean(state.viewer) ||
    Boolean(state.quickMenu && state.quickMenu.resumeTitle) ||
    Boolean(state.music && state.music.now && state.music.now.playing) ||
    Boolean(restEl && restEl.classList.contains('deep'))
  );
}

/** Joue le thème musical local d'un jeu (OST) en baissant doucement l'ambiance */
export function playGameTheme(url) {
  if (!url || typeof url !== 'string') {
    stopGameTheme();
    return;
  }
  if (typeof window === 'undefined' || typeof window.Audio !== 'function') return;
  if (typeof navigator !== 'undefined' && /jsdom/i.test(navigator.userAgent || '')) return;
  if (gameThemeBlocked()) {
    stopGameTheme(true);
    return;
  }
  if (gameTheme && gameTheme.url === url) {
    if (gameTheme.stopping) {
      gameTheme.stopping = false;
      setAmbienceDucked(true);
      fadeAudioVolume(gameTheme, THEME_VOLUME, THEME_FADE_IN_MS);
    }
    return;
  }
  if (gameTheme) {
    const prev = gameTheme;
    gameTheme = null;
    disposeGameTheme(prev);
  }
  try {
    const audio = new window.Audio();
    audio.loop = true;
    audio.volume = 0;
    audio.src = url;
    const entry = { audio, url, fadeTimer: null, stopping: false };
    gameTheme = entry;
    setAmbienceDucked(true);
    const playing = typeof audio.play === 'function' ? audio.play() : null;
    if (playing && typeof playing.then === 'function') {
      playing.then(
        () => {
          if (gameTheme === entry && !entry.stopping) {
            fadeAudioVolume(entry, THEME_VOLUME, THEME_FADE_IN_MS);
          }
        },
        () => {
          if (gameTheme === entry) {
            gameTheme = null;
            disposeGameTheme(entry);
            setAmbienceDucked(false);
          }
        }
      );
    } else {
      fadeAudioVolume(entry, THEME_VOLUME, THEME_FADE_IN_MS);
    }
  } catch (_) {
    gameTheme = null;
    setAmbienceDucked(false);
  }
}

/** Arrête le thème musical du jeu (fondu 350 ms par défaut, ou immédiat si instant = true) */
export function stopGameTheme(instant = false) {
  const entry = gameTheme;
  if (!entry) {
    setAmbienceDucked(false);
    return;
  }
  if (instant) {
    gameTheme = null;
    disposeGameTheme(entry);
    setAmbienceDucked(false);
    return;
  }
  if (entry.stopping) return;
  entry.stopping = true;
  fadeAudioVolume(entry, 0, THEME_FADE_OUT_MS, () => {
    disposeGameTheme(entry);
    if (gameTheme === entry) {
      gameTheme = null;
      setAmbienceDucked(false);
    }
  });
}

/** Rien d'autre ne se joue, et quelqu'un regarde l'accueil */
export function ambienceFits() {
  const restEl = document.getElementById('restScreen');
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
    !(restEl && restEl.classList.contains('deep'))
  );
}

export function checkAmbience() {
  // Spotify peut démarrer ailleurs que dans Vesper
  if (prefs.ambience && !document.hidden && document.hasFocus() && Date.now() - lastMusicCheck > 5000) {
    lastMusicCheck = Date.now();
    refreshMusic();
  }
  if (gameTheme && gameThemeBlocked()) {
    stopGameTheme(false);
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
      fade(engine, ducked ? DUCK_LEVEL : LEVEL, FADE_S);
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
