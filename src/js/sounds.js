/* Sons des menus, fabriqués par Vesper : aucun fichier à charger, aucun retard */
(function () {
  'use strict';

  // Notes d'un son : [fréquence, départ, durée, volume], en Hz et secondes
  const SOUNDS = {
    move: [[620, 0, 0.045, 0.1]],
    tab: [[500, 0, 0.06, 0.12], [750, 0.03, 0.07, 0.1]],
    confirm: [[523, 0, 0.09, 0.16], [784, 0.05, 0.14, 0.14]],
    back: [[523, 0, 0.07, 0.13], [392, 0.045, 0.1, 0.12]],
    success: [[523, 0, 0.1, 0.13], [659, 0.08, 0.1, 0.13], [784, 0.16, 0.2, 0.13]],
    error: [[220, 0, 0.12, 0.2], [185, 0.13, 0.18, 0.2]]
  };
  const IDLE_MS = 8000;

  let context = null;
  let idleTimer = null;

  function playNotes(notes) {
    const start = context.currentTime + 0.005;
    notes.forEach(([frequency, delay, length, volume]) => {
      const tone = context.createOscillator();
      const gain = context.createGain();
      tone.type = 'triangle';
      tone.frequency.value = frequency;
      const at = start + delay;
      gain.gain.setValueAtTime(0.0001, at);
      gain.gain.exponentialRampToValueAtTime(volume, at + 0.006);
      gain.gain.exponentialRampToValueAtTime(0.0001, at + length);
      tone.connect(gain).connect(context.destination);
      tone.start(at);
      tone.stop(at + length + 0.02);
    });
  }

  window.VesperSounds = {
    play(name) {
      const notes = SOUNDS[name];
      if (!notes || document.hidden) return;
      try {
        if (!context) context = new AudioContext({ latencyHint: 'interactive' });
        if (context.state === 'running') playNotes(notes);
        else context.resume().then(() => playNotes(notes), () => {});
        // Au repos, la sortie audio est rendue à Windows et au jeu
        clearTimeout(idleTimer);
        idleTimer = setTimeout(() => context.suspend(), IDLE_MS);
      } catch (_) {
        // Pas de sortie audio : les menus marchent sans son
      }
    }
  };
})();
