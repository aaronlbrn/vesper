/* Musique d'ambiance de l'accueil : des accords très lents, jamais deux fois dans le même ordre. Une pour la journée, une pour le soir */
import { isBooting } from './boot.js';
import { refreshMusic } from './music.js';
import { prefs } from './prefs.js';
import { state } from './state.js';
import { areVesperSoundsMuted } from './theme.js';

const CHECK_MS = 1500;
const FADE_S = 3;
const CROSS_S = 6;
const EVENING_HOUR = 20;
const MORNING_HOUR = 8;
const NIGHT_LIGHT_SHARE = 0.6; // la Veilleuse, plus bas que l'accueil
const THEME_VOLUME = 0.38;
const THEME_FADE_IN_MS = 800;
const THEME_FADE_OUT_MS = 350;
const VEIL_OPEN_HZ = 18000;
const VEIL_MUFFLED_HZ = 460;

// Ré majeur, comme les sons des menus : rien ne sonne faux par-dessus
interface Mood {
  level: number;
  duck: number;
  chordS: number;
  cutoff: number;
  breath: number;
  depth: number;
  detune: number;
  room: number;
  chords: number[][];
  sparks?: number[];
  melodies?: number[][];
}

const MOODS: Record<string, Mood> = {
  day: {
    level: 0.12,
    duck: 0.015,
    chordS: 15,
    cutoff: 950,
    breath: 0.045,
    depth: 380,
    detune: 0.0015, // chaque note ondule contre son double
    room: 4.5,
    chords: [
      [73.42, 146.83, 220, 329.63, 369.99],
      [61.74, 123.47, 185, 293.66, 440],
      [98, 146.83, 246.94, 293.66, 440],
      [110, 164.81, 220, 293.66, 329.63],
      [82.41, 123.47, 196, 293.66, 369.99]
    ],
    sparks: [587.33, 659.25, 880, 987.77, 1174.66]
  },
  // Plus grave, plus lente et plus sombre. À la place des éclats, trois notes de piano feutré qui descendent
  evening: {
    level: 0.075,
    duck: 0.01,
    chordS: 21,
    cutoff: 560,
    breath: 0.028,
    depth: 150,
    detune: 0.0008,
    room: 6,
    chords: [
      [73.42, 110, 185, 220, 329.63],
      [61.74, 123.47, 185, 220, 293.66],
      [98, 146.83, 220, 246.94, 293.66],
      [82.41, 123.47, 196, 246.94, 369.99],
      [110, 164.81, 220, 246.94, 293.66]
    ],
    melodies: [
      [440, 369.99, 293.66],
      [493.88, 440, 369.99],
      [587.33, 493.88, 440],
      [493.88, 392, 329.63],
      [440, 329.63, 293.66]
    ]
  }
};

type AmbienceEngine = ReturnType<typeof makeEngine<AudioContext>>;

let engine: AmbienceEngine | null = null;
let leaving: AmbienceEngine | null = null;
let playing: string | null = null;
let ducked = false;
let lastMusicCheck = 0;
/** La musique d'un jeu, jouée depuis un fichier de ce PC */
interface GameTheme {
  audio: HTMLAudioElement;
  url: string;
  fadeTimer: ReturnType<typeof setInterval> | null;
  stopping: boolean;
}

let gameTheme: GameTheme | null = null;

/** Celle du soir de 20 h à 8 h, sauf si l'une des deux a été choisie */
export function ambienceMood(now = new Date(Date.now())) {
  if (MOODS[prefs.ambience_mood]) return prefs.ambience_mood;
  const hour = now.getHours();
  return hour >= EVENING_HOUR || hour < MORNING_HOUR ? 'evening' : 'day';
}

export function makeEngine<C extends BaseAudioContext>(ctx: C, level = 0, name = 'day') {
  const mood = MOODS[name];
  const master = ctx.createGain();
  master.gain.value = level;
  master.connect(ctx.destination);
  const veil = ctx.createBiquadFilter();
  veil.type = 'lowpass';
  veil.frequency.value = VEIL_OPEN_HZ;
  veil.Q.value = 0.5;
  veil.connect(master);
  const warm = ctx.createBiquadFilter();
  warm.type = 'lowpass';
  warm.frequency.value = mood.cutoff;
  warm.Q.value = 0.3;
  // Le filtre s'ouvre et se ferme comme une respiration
  const breath = ctx.createOscillator();
  const depth = ctx.createGain();
  breath.frequency.value = mood.breath;
  depth.gain.value = mood.depth;
  breath.connect(depth).connect(warm.frequency);
  breath.start();
  const room = window.VesperSounds.makeRoom(ctx, mood.room);
  const wet = ctx.createGain();
  wet.gain.value = 0.9;
  warm.connect(veil);
  warm.connect(room).connect(wet).connect(veil);
  return { ctx, mood, master, warm, veil, room, muffled: false, next: 0, chord: 0, timer: null as ReturnType<typeof setInterval> | null };
}

function note({ ctx }: Pick<AmbienceEngine, 'ctx'>, to: AudioNode, type: OscillatorType, frequency: number, at: number, rise: number, length: number, volume: number, pan: number) {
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

/** Une touche à peine enfoncée, qui s'éteint seule */
function felt({ ctx, warm }: Pick<AmbienceEngine, 'ctx' | 'warm'>, frequency: number, at: number) {
  const pan = Math.random() * 0.6 - 0.3;
  for (const [harmonic, volume] of [[1, 0.2], [2, 0.03]]) {
    const osc = ctx.createOscillator();
    osc.type = 'sine';
    osc.frequency.value = frequency * harmonic;
    const gain = ctx.createGain();
    gain.gain.setValueAtTime(0, at);
    gain.gain.linearRampToValueAtTime(volume, at + 0.07);
    gain.gain.setTargetAtTime(0, at + 0.07, 1.4 / harmonic);
    const side = ctx.createStereoPanner();
    side.pan.value = pan;
    osc.connect(gain).connect(side).connect(warm);
    osc.start(at);
    osc.stop(at + 9);
    osc.onended = () => side.disconnect();
  }
}

/** Écrit les accords jusqu'à ce moment, en secondes */
export function compose(e: AmbienceEngine, until: number) {
  const { chordS, chords, detune, sparks, melodies } = e.mood;
  while (e.next < until) {
    const at = Math.max(e.next, e.ctx.currentTime + 0.1);
    chords[e.chord].forEach((f, i) => {
      const volume = [0.3, 0.2, 0.13, 0.08, 0.06][i];
      const pan = [0, -0.35, 0.35, -0.6, 0.6][i];
      // Le tout premier accord arrive plus vite, sinon l'accueil semble muet
      const rise = e.next ? 0.4 : 0.15;
      note(e, e.warm, 'triangle', f * (1 - detune), at, chordS * rise, chordS * 1.35, volume, pan);
      note(e, e.warm, 'sine', f * (1 + detune), at, chordS * (rise + 0.05), chordS * 1.3, volume, -pan);
    });
    for (let i = 0; sparks && i < 2; i++) {
      const f = sparks[Math.floor(Math.random() * sparks.length)];
      note(e, e.room, 'sine', f, at + 2 + Math.random() * (chordS - 4), 0.9, 4, 0.022, Math.random() * 1.4 - 0.7);
    }
    if (melodies) {
      let when = at + 5 + Math.random() * 3;
      for (const f of melodies[e.chord]) {
        // Une note sur quatre se tait : la phrase ne se répète pas
        if (Math.random() > 0.25) felt(e, f, when);
        when += 3.5 + Math.random() * 1.5;
      }
    }
    e.chord = (e.chord + 1 + Math.floor(Math.random() * (chords.length - 1))) % chords.length;
    e.next = at + chordS;
  }
}

function fade({ ctx, master }: Pick<AmbienceEngine, 'ctx' | 'master'>, level: number, seconds: number) {
  const now = ctx.currentTime;
  master.gain.cancelScheduledValues(now);
  master.gain.setValueAtTime(master.gain.value, now);
  master.gain.linearRampToValueAtTime(level, now + seconds);
}

function wantedLevel(mood: Mood) {
  const share = !state.nightLight ? 1 : state.nightLight.dimming ? 0 : NIGHT_LIGHT_SHARE;
  return (share * (ducked ? mood.duck : mood.level) * prefs.ambience_volume) / 50;
}

export function setAmbienceDucked(on: boolean) {
  ducked = Boolean(on);
  if (!engine) return;
  try {
    fade(engine, wantedLevel(engine.mood), ducked ? 0.45 : 0.9);
  } catch (_) {}
}

/** Un tiroir ou une fiche recouvre l'accueil : l'ambiance passe derrière un verre dépoli */
export function isAmbienceMuffled() {
  return Boolean(
    (state.quickMenu && state.quickMenu.open) ||
    (state.settings && state.settings.mode) ||
    (state.gameHub && state.gameHub.open) ||
    (state.filterDrawer && state.filterDrawer.open)
  );
}

export function syncAmbienceVeil(instant = false) {
  if (!engine || !engine.veil) return;
  const muffled = isAmbienceMuffled();
  if (muffled === engine.muffled && !instant) return;
  engine.muffled = muffled;
  const target = muffled ? VEIL_MUFFLED_HZ : VEIL_OPEN_HZ;
  try {
    const { ctx, veil } = engine;
    const now = ctx.currentTime;
    veil.frequency.cancelScheduledValues(now);
    if (instant) {
      veil.frequency.setValueAtTime(target, now);
    } else {
      veil.frequency.setValueAtTime(veil.frequency.value || (muffled ? VEIL_OPEN_HZ : VEIL_MUFFLED_HZ), now);
      veil.frequency.linearRampToValueAtTime(target, now + (muffled ? 0.45 : 0.6));
    }
  } catch (_) {}
}

/** Le volume vient de changer : sans clic, et sans attendre la prochaine vérification. Plus lentement pour la Veilleuse */
export function applyAmbienceVolume(seconds = 0.15) {
  checkAmbience();
  if (!engine) return;
  try {
    fade(engine, wantedLevel(engine.mood), seconds);
  } catch (_) {}
}

function fadeAudioVolume(entry: GameTheme, target: number, durationMs: number, onDone?: () => unknown) {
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
  const stepMs = 16;
  entry.fadeTimer = setInterval(() => {
    const progress = Math.min(1, (Date.now() - startAt) / durationMs);
    const eased = progress * progress * (3 - 2 * progress);
    const vol = startVol + (target - startVol) * eased;
    try {
      audio.volume = Math.max(0, Math.min(1, vol));
    } catch (_) {}
    if (progress >= 1) {
      clearInterval(entry.fadeTimer!);
      entry.fadeTimer = null;
      if (onDone) onDone();
    }
  }, stepMs);
  if (entry.fadeTimer && typeof entry.fadeTimer.unref === 'function') entry.fadeTimer.unref();
}

function disposeGameTheme(entry: GameTheme) {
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
    Boolean(state.night || state.nightLight) ||
    Boolean(state.launching || state.goodNight) ||
    Boolean(state.overGame) ||
    Boolean(state.viewer) ||
    Boolean(state.quickMenu && state.quickMenu.resumeTitle) ||
    Boolean(state.music && state.music.now && state.music.now.playing) ||
    Boolean(restEl && restEl.classList.contains('deep'))
  );
}

/** Joue le thème musical local d'un jeu (OST) en baissant doucement l'ambiance */
export function playGameTheme(url: string) {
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
    const entry: GameTheme = { audio, url, fadeTimer: null, stopping: false };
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
    prefs.ambience_volume > 0 &&
    !areVesperSoundsMuted() &&
    // La Veilleuse la demande, même en mode nuit
    (!state.night || Boolean(state.nightLight)) &&
    !isBooting() &&
    !document.hidden &&
    document.hasFocus() &&
    !state.overGame &&
    !state.launching &&
    !state.goodNight &&
    !state.viewer &&
    !state.quickMenu.resumeTitle &&
    !(state.music.now && state.music.now.playing) &&
    !(restEl && restEl.classList.contains('deep'))
  );
}

function start(mood: string, seconds: number) {
  const mine = makeEngine(new AudioContext({ latencyHint: 'playback' }), 0, mood);
  engine = mine;
  syncAmbienceVeil(true);
  const ahead = () => compose(mine, mine.ctx.currentTime + 4);
  ahead();
  mine.timer = setInterval(ahead, 2000);
  fade(mine, wantedLevel(mine.mood), seconds);
}

// Sans coupure sèche ; la sortie audio est rendue à Windows
function stop(used: AmbienceEngine | null, seconds: number) {
  if (!used) return;
  clearInterval(used.timer!);
  fade(used, 0, seconds);
  setTimeout(() => used.ctx.close().catch(() => {}), seconds * 1000 + 300);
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
  syncAmbienceVeil();
  const mood = ambienceFits() ? ambienceMood() : null;
  if (mood === playing) return;
  playing = mood;
  try {
    const used = engine;
    engine = null;
    if (mood) {
      // Le soir venu, l'une s'efface pendant que l'autre arrive
      stop(used, CROSS_S);
      leaving = used;
      start(mood, used ? CROSS_S : FADE_S);
    } else {
      // Vite pour un jeu ou une musique
      stop(used, 0.6);
      stop(leaving, 0.6);
      leaving = null;
    }
  } catch (_) {
    // Pas de sortie audio
  }
}

export function startAmbience() {
  setInterval(checkAmbience, CHECK_MS);
  window.addEventListener('blur', checkAmbience);
}
