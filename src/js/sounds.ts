/* Sons des menus, fabriqués par Vesper : aucun fichier à charger, aucun retard.
   Esthétique console PlayStation : navigation précise (mix micro-clic + éclat soyeux),
   validation cristalline douce, souffle filtré et lancement cinématique grave. */
(function () {
  'use strict';

  const IDLE_MS = 8000;
  const HELD_MS = 150; // bouton maintenu : les sons se font discrets
  const LATE_MS = 1000; // un son en attente plus vieux que ça ne répond plus à rien

  /* Familles de sons : même esthétique, autre matière selon le thème. */
  const PACKS: Record<string, SoundPack> = {
    verre: { pitch: 1, lp: 1, room: 1, wave: 'sine' },
    velours: { pitch: 0.82, lp: 0.68, room: 1.25, wave: 'sine' },
    bois: { pitch: 0.9, lp: 0.78, room: 0.55, wave: 'triangle' },
    retro: { pitch: 1.05, lp: 1.3, room: 0.12, wave: 'square' }
  };

  type Stage = ReturnType<typeof makeStage<BaseAudioContext>>;
  type SoundPack = { pitch: number; lp: number; room: number; wave: OscillatorType };
  type Recipe = (ctx: BaseAudioContext, noise: AudioBuffer, bus: AudioNode, t: number, p: number, k: SoundPack) => { wet: number; seconds: number; own?: boolean };

  function makeNoise(ctx: BaseAudioContext, seconds: number, shape: (t: number) => number) {
    const buffer = ctx.createBuffer(2, Math.ceil(ctx.sampleRate * seconds), ctx.sampleRate);
    for (let side = 0; side < 2; side++) {
      const data = buffer.getChannelData(side);
      let lp = 0;
      for (let i = 0; i < data.length; i++) {
        const raw = (Math.random() * 2 - 1) * shape(i / data.length);
        lp = lp * 0.6 + raw * 0.4;
        data[i] = lp;
      }
    }
    return buffer;
  }

  function makeWhiteNoise(ctx: BaseAudioContext, seconds: number) {
    const buffer = ctx.createBuffer(1, Math.ceil(ctx.sampleRate * seconds), ctx.sampleRate);
    const data = buffer.getChannelData(0);
    for (let i = 0; i < data.length; i++) data[i] = Math.random() * 2 - 1;
    return buffer;
  }

  function makeRoom(ctx: BaseAudioContext, seconds: number) {
    const room = ctx.createConvolver();
    room.buffer = makeNoise(ctx, seconds, (t) => (1 - t) ** 3.8);
    return room;
  }

  // Sortie commune : son direct, réverbération sombre et soyeuse, limiteur contre les pics
  function makeStage<C extends BaseAudioContext>(ctx: C, room = makeRoom(ctx, 1.3), noise = makeWhiteNoise(ctx, 2)) {
    const out = ctx.createDynamicsCompressor();
    out.threshold.value = -8;
    out.ratio.value = 6;
    out.attack.value = 0.002;
    out.release.value = 0.12;
    const master = ctx.createGain();
    master.gain.value = 0.62;
    master.connect(out).connect(ctx.destination);

    const soft = ctx.createBiquadFilter();
    soft.type = 'lowpass';
    soft.frequency.value = 2400;
    const clear = ctx.createBiquadFilter();
    clear.type = 'highpass';
    clear.frequency.value = 180;
    room.connect(soft).connect(clear).connect(master);
    return { ctx, master, room, noise };
  }

  function tone(ctx: BaseAudioContext, dest: AudioNode, type: OscillatorType, f0: number, f1: number, at: number, rise: number, tau: number, dur: number, amp: number, lpFreq: number) {
    const osc = ctx.createOscillator();
    osc.type = type;
    osc.frequency.setValueAtTime(f0, at);
    if (f1 && f1 !== f0) osc.frequency.exponentialRampToValueAtTime(f1, at + dur);

    const env = ctx.createGain();
    env.gain.setValueAtTime(0.0001, at);
    env.gain.linearRampToValueAtTime(amp, at + rise);
    env.gain.setTargetAtTime(0.0001, at + rise, Math.max(0.002, tau));

    if (lpFreq > 0) {
      const f = ctx.createBiquadFilter();
      f.type = 'lowpass';
      f.frequency.value = lpFreq;
      osc.connect(f).connect(env).connect(dest);
    } else {
      osc.connect(env).connect(dest);
    }
    osc.start(at);
    osc.stop(at + dur + 0.06);
  }

  function air(ctx: BaseAudioContext, noise: AudioBuffer, dest: AudioNode, at: number, rise: number, tau: number, dur: number, f0: number, f1: number, q: number, amp: number) {
    const src = ctx.createBufferSource();
    src.buffer = noise;
    src.loop = true;
    const bp = ctx.createBiquadFilter();
    bp.type = 'bandpass';
    bp.Q.value = q;
    bp.frequency.setValueAtTime(f0, at);
    if (f1 && f1 !== f0) bp.frequency.exponentialRampToValueAtTime(f1, at + dur);

    const env = ctx.createGain();
    env.gain.setValueAtTime(0.0001, at);
    env.gain.linearRampToValueAtTime(amp, at + rise);
    env.gain.setTargetAtTime(0.0001, at + rise, Math.max(0.002, tau));

    src.connect(bp).connect(env).connect(dest);
    src.start(at);
    src.stop(at + dur + 0.05);
  }

  /** Le déclic d'un interrupteur, puis ses deux notes */
  function flip(ctx: BaseAudioContext, noise: AudioBuffer, bus: AudioNode, t: number, p: number, k: SoundPack, [first, second]: number[]) {
    const amp = k.wave === 'square' ? 0.065 : 0.17;
    air(ctx, noise, bus, t, 0.001, 0.004, 0.026, 2600 * p, 3300 * p, 1.7, 0.12);
    tone(ctx, bus, 'sine', 210 * p, 150 * p, t, 0.0015, 0.007, 0.03, 0.18, 700 * k.lp);
    tone(ctx, bus, k.wave, first * p, first * p, t + 0.002, 0.003, 0.026, 0.1, amp, 2200 * k.lp);
    tone(ctx, bus, k.wave, second * p, second * p, t + 0.05, 0.004, 0.05, 0.2, amp * 0.9, 2300 * k.lp);
    return { wet: 0.18, seconds: 0.38 };
  }

  /* Chaque recette renvoie sa durée en secondes pour débrancher proprement la réverb. */
  const RECIPES: Record<string, Recipe> = {
    // Mix A+C : micro-clic tactile précis (8 ms) + très légère brillance soyeuse PS5
    move(ctx: BaseAudioContext, noise: AudioBuffer, bus: AudioNode, t: number, p: number, k: SoundPack) {
      air(ctx, noise, bus, t, 0.001, 0.0038, 0.028, 3300 * p, 4100 * p, 1.9, 0.22);
      tone(ctx, bus, 'triangle', 180, 180, t, 0.001, 0.0038, 0.024, 0.1, 400 * k.lp);
      tone(ctx, bus, k.wave, 1567.98 * p, 1567.98 * p, t, 0.002, 0.0065, 0.045, k.wave === 'square' ? 0.012 : 0.024, 3400 * k.lp);
      return { wet: 0.09, seconds: 0.16 };
    },
    limit(ctx: BaseAudioContext, _noise: AudioBuffer, bus: AudioNode, t: number, p: number, k: SoundPack) {
      tone(ctx, bus, 'sine', 120 * p, 72 * p, t, 0.002, 0.016, 0.07, 0.38, 320 * k.lp);
      return { wet: 0.04, seconds: 0.18 };
    },
    tab(ctx: BaseAudioContext, noise: AudioBuffer, bus: AudioNode, t: number, p: number, k: SoundPack) {
      air(ctx, noise, bus, t, 0.025, 0.024, 0.11, 950, 2100, 1.1, 0.14);
      tone(ctx, bus, k.wave, 540 * p, 440 * p, t, 0.002, 0.009, 0.035, 0.2, 1800 * k.lp);
      tone(ctx, bus, 'sine', 175, 115, t, 0.002, 0.01, 0.038, 0.18, 0);
      tone(ctx, bus, k.wave, 740 * p, 680 * p, t + 0.042, 0.003, 0.018, 0.07, 0.16, 2200 * k.lp);
      return { wet: 0.16, seconds: 0.32 };
    },
    confirm(ctx: BaseAudioContext, noise: AudioBuffer, bus: AudioNode, t: number, p: number, k: SoundPack) {
      tone(ctx, bus, 'sine', 340 * p, 210 * p, t, 0.0015, 0.009, 0.034, 0.26, 1200 * k.lp);
      tone(ctx, bus, k.wave, 523.25 * p, 523.25 * p, t + 0.003, 0.004, 0.042, 0.18, k.wave === 'square' ? 0.08 : 0.2, 2200 * k.lp);
      tone(ctx, bus, 'sine', 1046.5 * p, 1046.5 * p, t + 0.003, 0.003, 0.022, 0.1, 0.045, 2600 * k.lp);
      tone(ctx, bus, k.wave, 783.99 * p, 783.99 * p, t + 0.028, 0.006, 0.068, 0.28, k.wave === 'square' ? 0.065 : 0.16, 2400 * k.lp);
      air(ctx, noise, bus, t, 0.006, 0.014, 0.055, 1500, 2400, 1.0, 0.07);
      return { wet: 0.24, seconds: 0.55 };
    },
    back(ctx: BaseAudioContext, noise: AudioBuffer, bus: AudioNode, t: number, p: number, k: SoundPack) {
      tone(ctx, bus, 'sine', 160, 120, t, 0.002, 0.012, 0.045, 0.18, 450 * k.lp);
      tone(ctx, bus, k.wave, 523.25 * p, 523.25 * p, t, 0.003, 0.018, 0.07, k.wave === 'square' ? 0.07 : 0.16, 1400 * k.lp);
      tone(ctx, bus, k.wave, 392 * p, 392 * p, t + 0.026, 0.005, 0.036, 0.15, k.wave === 'square' ? 0.065 : 0.15, 1150 * k.lp);
      air(ctx, noise, bus, t, 0.008, 0.022, 0.085, 1600, 750, 1.0, 0.09);
      return { wet: 0.18, seconds: 0.4 };
    },
    open(ctx: BaseAudioContext, noise: AudioBuffer, bus: AudioNode, t: number, _p: number, k: SoundPack) {
      tone(ctx, bus, 'sine', 78, 110, t, 0.055, 0.075, 0.28, 0.3, 0);
      air(ctx, noise, bus, t, 0.1, 0.06, 0.3, 550, 2400, 1.1, 0.14);
      tone(ctx, bus, 'sine', 349.23, 349.23, t + 0.02, 0.045, 0.12, 0.45, 0.11, 1600 * k.lp);
      tone(ctx, bus, 'sine', 523.25, 523.25, t + 0.045, 0.065, 0.14, 0.52, 0.1, 1900 * k.lp);
      tone(ctx, bus, 'sine', 783.99, 783.99, t + 0.08, 0.095, 0.15, 0.58, 0.065, 2200 * k.lp);
      return { wet: 0.42, seconds: 1.0 };
    },
    close(ctx: BaseAudioContext, noise: AudioBuffer, bus: AudioNode, t: number, _p: number, k: SoundPack) {
      tone(ctx, bus, 'sine', 105, 70, t + 0.015, 0.012, 0.055, 0.2, 0.24, 0);
      air(ctx, noise, bus, t, 0.025, 0.05, 0.2, 1900, 550, 1.1, 0.12);
      tone(ctx, bus, 'sine', 523.25, 440, t, 0.008, 0.045, 0.17, 0.09, 1500 * k.lp);
      tone(ctx, bus, 'sine', 349.23, 310, t + 0.035, 0.02, 0.06, 0.24, 0.08, 1200 * k.lp);
      return { wet: 0.26, seconds: 0.55 };
    },
    // Lancement cinématique grave : souffle qui monte + nappe sus2 sombre, zéro arpège
    launch(ctx: BaseAudioContext, noise: AudioBuffer, bus: AudioNode, t: number) {
      tone(ctx, bus, 'sine', 140, 68, t, 0.004, 0.045, 0.16, 0.24, 320);
      tone(ctx, bus, 'sine', 65.41, 65.41, t + 0.02, 0.28, 0.55, 1.85, 0.26, 0);
      tone(ctx, bus, 'sine', 130.81, 130.81, t + 0.02, 0.32, 0.5, 1.75, 0.14, 0);
      const padLp = ctx.createBiquadFilter();
      padLp.type = 'lowpass';
      padLp.Q.value = 0.7;
      padLp.frequency.setValueAtTime(420, t + 0.04);
      padLp.frequency.exponentialRampToValueAtTime(1550, t + 0.9);
      padLp.frequency.exponentialRampToValueAtTime(520, t + 1.95);
      padLp.connect(bus);
      [
        [130.81, 0.15, 0.095],
        [196.0, 0.22, 0.085],
        [293.66, 0.3, 0.07],
        [392.0, 0.36, 0.048]
      ].forEach(([f, rise, amp]) => {
        tone(ctx, padLp, 'sine', f * 0.9985, f * 0.9985, t + 0.04, rise, 0.52, 1.85, amp, 0);
        tone(ctx, padLp, 'sine', f * 1.0015, f * 1.0015, t + 0.04, rise, 0.52, 1.85, amp, 0);
      });
      air(ctx, noise, bus, t, 0.38, 0.24, 1.15, 380, 1900, 1.0, 0.11);
      tone(ctx, bus, 'sine', 783.99, 783.99, t + 0.18, 0.22, 0.3, 0.95, 0.04, 2200);
      return { wet: 0.52, seconds: 2.5, own: true };
    },
    boot(ctx: BaseAudioContext, noise: AudioBuffer, bus: AudioNode, t: number) {
      tone(ctx, bus, 'sine', 65.41, 65.41, t, 0.45, 0.9, 3.0, 0.18, 0);
      tone(ctx, bus, 'sine', 130.81, 130.81, t + 0.15, 0.5, 0.85, 2.9, 0.12, 0);
      const padLp = ctx.createBiquadFilter();
      padLp.type = 'lowpass';
      padLp.frequency.setValueAtTime(360, t);
      padLp.frequency.exponentialRampToValueAtTime(1700, t + 1.4);
      padLp.frequency.exponentialRampToValueAtTime(600, t + 3.1);
      padLp.connect(bus);
      [
        [196.0, 0.4, 0.075],
        [293.66, 0.7, 0.065],
        [392.0, 1.0, 0.05]
      ].forEach(([f, delay, amp]) => {
        tone(ctx, padLp, 'sine', f * 0.998, f * 0.998, t + delay, 0.45, 0.75, 2.4, amp, 0);
        tone(ctx, padLp, 'sine', f * 1.002, f * 1.002, t + delay, 0.45, 0.75, 2.4, amp, 0);
      });
      air(ctx, noise, bus, t + 0.1, 1.0, 0.4, 2.0, 420, 1600, 1.0, 0.06);
      tone(ctx, bus, 'sine', 1174.66, 1174.66, t + 1.2, 0.12, 0.45, 1.5, 0.035, 2600);
      return { wet: 0.72, seconds: 3.6, own: true };
    },
    // Démarrage court : le même accord, posé en une seconde
    bootShort(ctx: BaseAudioContext, noise: AudioBuffer, bus: AudioNode, t: number) {
      tone(ctx, bus, 'sine', 65.41, 65.41, t, 0.12, 0.4, 1.5, 0.18, 0);
      tone(ctx, bus, 'sine', 130.81, 130.81, t + 0.02, 0.15, 0.4, 1.45, 0.12, 0);
      [
        [196.0, 0.04, 0.09],
        [293.66, 0.14, 0.08],
        [392.0, 0.24, 0.06]
      ].forEach(([f, delay, amp]) => {
        tone(ctx, bus, 'sine', f * 0.998, f * 0.998, t + delay, 0.14, 0.36, 1.3, amp, 1500);
        tone(ctx, bus, 'sine', f * 1.002, f * 1.002, t + delay, 0.14, 0.36, 1.3, amp, 1500);
      });
      air(ctx, noise, bus, t, 0.3, 0.2, 0.9, 420, 1600, 1.0, 0.05);
      tone(ctx, bus, 'sine', 1174.66, 1174.66, t + 0.36, 0.05, 0.3, 1.1, 0.035, 2600);
      return { wet: 0.6, seconds: 1.9, own: true };
    },
    trophy(ctx: BaseAudioContext, noise: AudioBuffer, bus: AudioNode, t: number) {
      tone(ctx, bus, 'sine', 196.0, 196.0, t, 0.02, 0.08, 0.3, 0.12, 0);
      tone(ctx, bus, 'sine', 783.99, 783.99, t, 0.006, 0.12, 0.48, 0.16, 3000);
      tone(ctx, bus, 'sine', 1567.98, 1567.98, t, 0.004, 0.05, 0.22, 0.045, 3400);
      tone(ctx, bus, 'sine', 1174.66, 1174.66, t + 0.095, 0.008, 0.22, 0.85, 0.16, 3200);
      tone(ctx, bus, 'sine', 1567.98, 1567.98, t + 0.17, 0.015, 0.28, 1.05, 0.09, 3400);
      air(ctx, noise, bus, t + 0.08, 0.08, 0.18, 0.5, 2600, 5200, 1.4, 0.03);
      return { wet: 0.55, seconds: 1.5, own: true };
    },
    welcome(ctx: BaseAudioContext, noise: AudioBuffer, bus: AudioNode, t: number) {
      tone(ctx, bus, 'sine', 130.81, 130.81, t, 0.35, 0.6, 2.0, 0.14, 900);
      tone(ctx, bus, 'sine', 196.0, 196.0, t + 0.12, 0.4, 0.6, 2.0, 0.1, 1200);
      tone(ctx, bus, 'sine', 523.25, 523.25, t + 0.35, 0.08, 0.32, 1.1, 0.075, 2200);
      tone(ctx, bus, 'sine', 783.99, 783.99, t + 0.52, 0.08, 0.4, 1.3, 0.07, 2400);
      air(ctx, noise, bus, t, 0.35, 0.3, 1.1, 500, 1800, 1.0, 0.05);
      return { wet: 0.6, seconds: 2.3, own: true };
    },
    notify(ctx: BaseAudioContext, _noise: AudioBuffer, bus: AudioNode, t: number) {
      tone(ctx, bus, 'sine', 196.0, 196.0, t, 0.02, 0.06, 0.24, 0.1, 0);
      tone(ctx, bus, 'sine', 783.99, 783.99, t, 0.006, 0.09, 0.36, 0.16, 3000);
      tone(ctx, bus, 'sine', 1567.98, 1567.98, t, 0.004, 0.04, 0.18, 0.04, 3400);
      tone(ctx, bus, 'sine', 1174.66, 1174.66, t + 0.085, 0.008, 0.15, 0.58, 0.15, 3200);
      tone(ctx, bus, 'sine', 2349.32, 2349.32, t + 0.085, 0.005, 0.05, 0.24, 0.03, 3800);
      return { wet: 0.45, seconds: 1.0, own: true };
    },
    error(ctx: BaseAudioContext, _noise: AudioBuffer, bus: AudioNode, t: number, p: number) {
      tone(ctx, bus, 'sine', 261.63 * p, 246.94 * p, t, 0.004, 0.035, 0.14, 0.16, 900);
      tone(ctx, bus, 'sine', 233.08 * p, 207.65 * p, t + 0.11, 0.004, 0.05, 0.2, 0.16, 800);
      tone(ctx, bus, 'sine', 95, 72, t, 0.002, 0.02, 0.09, 0.2, 260);
      tone(ctx, bus, 'sine', 85, 65, t + 0.11, 0.002, 0.025, 0.11, 0.18, 240);
      return { wet: 0.12, seconds: 0.45 };
    },
    // Favori ajouté : éclat cristallin ascendant à deux notes (La5 → Ré6), doux et joyeux
    favoriteOn(ctx: BaseAudioContext, noise: AudioBuffer, bus: AudioNode, t: number, p: number, k: SoundPack) {
      const bodyAmp = k.wave === 'square' ? 0.065 : 0.14;
      tone(ctx, bus, 'sine', 293.66 * p, 293.66 * p, t, 0.004, 0.045, 0.18, 0.065, 900 * k.lp);
      tone(ctx, bus, k.wave, 880.0 * p, 880.0 * p, t, 0.004, 0.055, 0.22, bodyAmp, 2800 * k.lp);
      tone(ctx, bus, 'sine', 1760.0 * p, 1760.0 * p, t + 0.002, 0.003, 0.038, 0.16, 0.04, 3800 * k.lp);
      tone(ctx, bus, k.wave, 1174.66 * p, 1174.66 * p, t + 0.068, 0.005, 0.095, 0.34, bodyAmp * 0.92, 3200 * k.lp);
      tone(ctx, bus, 'sine', 2349.32 * p, 2349.32 * p, t + 0.072, 0.004, 0.065, 0.26, 0.036, 4400 * k.lp);
      air(ctx, noise, bus, t + 0.04, 0.018, 0.045, 0.18, 3000, 5600, 1.5, 0.03);
      return { wet: 0.34, seconds: 0.45 };
    },
    // Favori retiré : carillon doux descendant à deux notes (Sol5 → Ré5)
    favoriteOff(ctx: BaseAudioContext, noise: AudioBuffer, bus: AudioNode, t: number, p: number, k: SoundPack) {
      const bodyAmp = k.wave === 'square' ? 0.055 : 0.12;
      tone(ctx, bus, k.wave, 783.99 * p, 783.99 * p, t, 0.003, 0.035, 0.14, bodyAmp, 2100 * k.lp);
      tone(ctx, bus, 'sine', 1567.98 * p, 1567.98 * p, t, 0.002, 0.02, 0.08, 0.022, 2600 * k.lp);
      tone(ctx, bus, k.wave, 587.33 * p, 587.33 * p, t + 0.055, 0.004, 0.058, 0.22, bodyAmp * 0.9, 1650 * k.lp);
      air(ctx, noise, bus, t, 0.008, 0.025, 0.1, 1800, 850, 1.2, 0.04);
      return { wet: 0.2, seconds: 0.32 };
    },
    // Interrupteur : deux notes proches, qui montent en marche et descendent en arrêt
    switchOn(ctx: BaseAudioContext, noise: AudioBuffer, bus: AudioNode, t: number, p: number, k: SoundPack) {
      return flip(ctx, noise, bus, t, p, k, [523.25, 783.99]);
    },
    switchOff(ctx: BaseAudioContext, noise: AudioBuffer, bus: AudioNode, t: number, p: number, k: SoundPack) {
      return flip(ctx, noise, bus, t, p, k, [587.33, 392]);
    },
    // Enfoncement immédiat (0 ms) d'un bouton maintenu : micro-choc feutré très discret
    press(ctx: BaseAudioContext, noise: AudioBuffer, bus: AudioNode, t: number, p: number, k: SoundPack) {
      tone(ctx, bus, 'sine', 155 * p, 92 * p, t, 0.001, 0.004, 0.022, 0.14, 380 * k.lp);
      air(ctx, noise, bus, t, 0.001, 0.003, 0.016, 1800 * p, 1200 * p, 1.5, 0.08);
      return { wet: 0.03, seconds: 0.1 };
    },
    // Cran de curseur (volume, luminosité, ambiance) : hauteur calée sur le pourcentage
    tick(ctx: BaseAudioContext, noise: AudioBuffer, bus: AudioNode, t: number, p: number, k: SoundPack) {
      tone(ctx, bus, k.wave, 440 * p, 440 * p, t, 0.0015, 0.008, 0.042, k.wave === 'square' ? 0.045 : 0.11, 2200 * k.lp);
      tone(ctx, bus, 'sine', 880 * p, 880 * p, t, 0.001, 0.004, 0.024, 0.028, 3000 * k.lp);
      air(ctx, noise, bus, t, 0.001, 0.003, 0.018, 2800 * p, 3400 * p, 1.8, 0.09);
      return { wet: 0.06, seconds: 0.14 };
    },
    // Touche du clavier à l'écran : clic sec et doux, jamais lourd en saisie rapide
    key(ctx: BaseAudioContext, noise: AudioBuffer, bus: AudioNode, t: number, p: number, k: SoundPack) {
      air(ctx, noise, bus, t, 0.001, 0.0032, 0.022, 2600 * p, 3500 * p, 2.0, 0.18);
      tone(ctx, bus, k.wave, 659.25 * p, 620 * p, t, 0.0015, 0.006, 0.032, k.wave === 'square' ? 0.035 : 0.095, 2400 * k.lp);
      return { wet: 0.05, seconds: 0.12 };
    },
    // Effacer au clavier à l'écran : souffle court descendant
    backspace(ctx: BaseAudioContext, noise: AudioBuffer, bus: AudioNode, t: number, p: number, k: SoundPack) {
      tone(ctx, bus, k.wave, 493.88 * p, 329.63 * p, t, 0.0015, 0.008, 0.042, k.wave === 'square' ? 0.04 : 0.1, 1600 * k.lp);
      air(ctx, noise, bus, t, 0.002, 0.007, 0.035, 1900, 900, 1.4, 0.1);
      return { wet: 0.07, seconds: 0.16 };
    },
    // Bonne nuit : accord descendant feutré en Ré majeur, miroir doux du démarrage
    goodNight(ctx: BaseAudioContext, noise: AudioBuffer, bus: AudioNode, t: number) {
      tone(ctx, bus, 'sine', 73.42, 73.42, t, 0.18, 0.45, 1.4, 0.14, 420);
      tone(ctx, bus, 'sine', 440.0, 440.0, t, 0.04, 0.22, 0.72, 0.08, 1600);
      tone(ctx, bus, 'sine', 369.99, 369.99, t + 0.16, 0.05, 0.26, 0.85, 0.08, 1300);
      tone(ctx, bus, 'sine', 293.66, 293.66, t + 0.34, 0.06, 0.38, 1.15, 0.09, 1000);
      air(ctx, noise, bus, t + 0.05, 0.25, 0.3, 0.9, 1200, 380, 1.0, 0.045);
      return { wet: 0.58, seconds: 1.8, own: true };
    },
    // Un jeu installé prend sa place : un souffle, puis deux notes quand la jaquette se pose
    arrive(ctx: BaseAudioContext, noise: AudioBuffer, bus: AudioNode, t: number) {
      air(ctx, noise, bus, t, 0.16, 0.08, 0.34, 700, 2200, 1.0, 0.06);
      tone(ctx, bus, 'sine', 196.0, 196.0, t + 0.24, 0.02, 0.09, 0.34, 0.1, 0);
      tone(ctx, bus, 'sine', 587.33, 587.33, t + 0.24, 0.012, 0.14, 0.5, 0.09, 2200);
      tone(ctx, bus, 'sine', 880.0, 880.0, t + 0.36, 0.014, 0.2, 0.75, 0.075, 2600);
      return { wet: 0.5, seconds: 1.3, own: true };
    },
    // Manette connectée : quinte douce montante (Ré5 → La5)
    padConnect(ctx: BaseAudioContext, _noise: AudioBuffer, bus: AudioNode, t: number) {
      tone(ctx, bus, 'sine', 587.33, 587.33, t, 0.005, 0.06, 0.24, 0.13, 2600);
      tone(ctx, bus, 'sine', 880.0, 880.0, t + 0.075, 0.006, 0.11, 0.38, 0.13, 2800);
      tone(ctx, bus, 'sine', 1760.0, 1760.0, t + 0.075, 0.004, 0.04, 0.16, 0.025, 3400);
      return { wet: 0.32, seconds: 0.65, own: true };
    },
    // Manette déconnectée : tierce douce descendante (Fa#5 → Ré5)
    padDisconnect(ctx: BaseAudioContext, _noise: AudioBuffer, bus: AudioNode, t: number) {
      tone(ctx, bus, 'sine', 739.99, 739.99, t, 0.005, 0.055, 0.22, 0.11, 2000);
      tone(ctx, bus, 'sine', 587.33, 554.37, t + 0.08, 0.006, 0.1, 0.34, 0.11, 1500);
      return { wet: 0.24, seconds: 0.55, own: true };
    }
  };

  function schedule(stage: Stage, name: string, when: number, { pan = 0, pitch = 1, volume = 1, pack = 'verre' } = {}) {
    const recipe = RECIPES[name];
    const { ctx, noise } = stage;
    const kind = PACKS[pack] || PACKS.verre;
    const bus = ctx.createStereoPanner();
    bus.pan.value = pan;
    const level = ctx.createGain();
    level.gain.value = volume;
    const send = ctx.createGain();
    bus.connect(level);
    level.connect(stage.master);
    level.connect(send).connect(stage.room);

    const info = recipe(ctx, noise, bus, when, pitch * kind.pitch, kind);
    send.gain.value = info.wet * (info.own ? 1 : kind.room);
    return { level, send, seconds: info.seconds + 0.15 };
  }

  type Scheduled = ReturnType<typeof schedule>;

  let stage: ReturnType<typeof makeStage<AudioContext>> | null = null;
  let idleTimer: ReturnType<typeof setTimeout> | null = null;
  let last = { name: '', at: 0 };
  let moveStreak = 0;
  let longest: Scheduled | null = null; // le dernier son long, que l'on peut faire taire

  // La sortie audio et ses matières, une par une : d'un bloc, elles feraient attendre le premier appui
  const parts: { ctx?: AudioContext; room?: ConvolverNode; noise?: AudioBuffer } = {};
  const MAKE = [
    () => (parts.ctx = new AudioContext({ latencyHint: 'interactive' })),
    () => (parts.room = makeRoom(parts.ctx!, 1.3)),
    () => (parts.noise = makeWhiteNoise(parts.ctx!, 2)),
    () => (stage = makeStage(parts.ctx!, parts.room, parts.noise))
  ];

  function makeNext() {
    MAKE[0]();
    MAKE.shift();
  }

  const whenIdle = (run: () => void) =>
    typeof window.requestIdleCallback === 'function' ? window.requestIdleCallback(run, { timeout: 1500 }) : setTimeout(run, 60);

  // Au repos, la sortie audio est rendue à Windows et au jeu
  function restLater() {
    clearTimeout(idleTimer!);
    idleTimer = setTimeout(() => stage!.ctx.suspend(), IDLE_MS);
  }

  function start(name: string, how: { pan?: number; pitch?: number; volume?: number; pack?: string }) {
    const used = schedule(stage!, name, stage!.ctx.currentTime + 0.004, how);
    if (used.seconds > 1.5) longest = used;
    setTimeout(() => {
      used.level.disconnect();
      used.send.disconnect();
    }, used.seconds * 1000);
  }

  window.VesperSounds = {
    names: Object.keys(RECIPES),
    pack: 'verre',
    volume: 1, // choisi dans les Réglages, baissé le soir, voir dusk.ts
    makeRoom,
    play(name, how = {}) {
      const { volume = this.volume } = how;
      if (!volume || !RECIPES[name] || (document.hidden && !how.always)) return;
      const now = Date.now();
      const held = name === last.name && now - last.at < HELD_MS;
      // Montée subtile de hauteur lors d'un défilement rapide consécutif
      if (name === 'move' && last.name === 'move' && now - last.at < 240) {
        moveStreak = Math.min(moveStreak + 1, 8);
      } else {
        moveStreak = 0;
      }
      // Au bout d'une liste, un seul choc, même si le bouton reste appuyé
      const bumping = name === 'limit' && last.name === 'limit' && now - last.at < 400;
      last = { name, at: now };
      if (bumping) return;
      try {
        while (MAKE.length) makeNext();
        const { ctx } = stage!;
        const streakPitch = name === 'move' ? 1 + Math.min(moveStreak, 8) * 0.014 : 1;
        // Jamais deux fois exactement le même son, comme un vrai objet
        const alive = {
          pan: how.pan || 0,
          pitch: (how.pitch || 1) * streakPitch * (0.994 + Math.random() * 0.012),
          volume: (held ? 0.55 : 1) * volume,
          pack: this.pack
        };
        // Sans geste, la sortie peut rester suspendue longtemps : à son réveil, les vieux sons ne partent pas en rafale
        if (ctx.state === 'running') start(name, alive);
        else ctx.resume().then(() => Date.now() - now < LATE_MS && start(name, alive), () => {});
        restLater();
      } catch (_) {
        // Pas de sortie audio : les menus marchent sans son
      }
    },
    /** Prépare tout sans rien jouer, par petits morceaux, quand la page n'a rien d'autre à faire */
    warm() {
      const next = () => {
        try {
          if (!MAKE.length) return;
          makeNext();
          if (MAKE.length) whenIdle(next);
          else restLater();
        } catch (_) {
          // Pas de sortie audio : le premier son réessaiera
        }
      };
      whenIdle(next);
    },
    /** Fait taire en douceur le long son en cours : le démarrage rejoué puis coupé */
    hush() {
      if (longest) longest.level.gain.setTargetAtTime(0, stage!.ctx.currentTime, 0.08);
      longest = null;
    },
    /** Le son fabriqué hors écoute, pour le mesurer */
    async render(name, seconds = 4, pack = 'verre') {
      const ctx = new OfflineAudioContext(2, 48000 * seconds, 48000);
      schedule(makeStage(ctx), name, 0.01, { pack });
      return ctx.startRendering();
    }
  };
})();
