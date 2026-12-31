/* La barre de volume des effets sonores : menus, démarrage et succès. La musique d'ambiance a la sienne */
import { showVolume, volumeHtml } from './ambience-volume.js';
import { applySoundsVolume } from './dusk.js';
import { sliderFeedback } from './feedback.js';
import { prefs, setPref } from './prefs.js';
import { VOLUME_STEP } from './sound.js';

export const soundsVolumeHtml = () => volumeHtml('sounds_volume');

/** Un petit cran sonne au nouveau volume : c'est lui qu'on règle */
export function setSoundsVolume(percent: number) {
  const volume = Math.round(Math.max(0, Math.min(100, percent)));
  if (volume === prefs.sounds_volume) return;
  setPref('sounds_volume', volume);
  applySoundsVolume();
  showVolume('sounds_volume');
  sliderFeedback(volume);
}

/** Gauche et droite, à la manette ou au clavier */
export function nudgeSoundsVolume(action: string) {
  const step = { left: -VOLUME_STEP, right: VOLUME_STEP }[action];
  if (step) setSoundsVolume(prefs.sounds_volume + step);
}
