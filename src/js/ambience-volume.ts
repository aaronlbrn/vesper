/* La barre de volume de la musique d'ambiance : la même au premier démarrage et dans les Réglages */
import { applyAmbienceVolume } from './ambience.js';
import { escapeHtml } from './format.js';
import { t } from './i18n.js';
import { prefs, setPref } from './prefs.js';
import { VOLUME_STEP } from './sound.js';

export const ambienceVolumeText = () => `${prefs.ambience_volume}\u00a0%`;

export function ambienceVolumeHtml() {
  return `<div class="level-slider" data-ambience-volume role="slider" aria-label="${escapeHtml(t('settings.ambience_volume'))}" aria-valuemin="0" aria-valuemax="100" aria-valuenow="${prefs.ambience_volume}">
      <div class="level-track"><i style="width:${prefs.ambience_volume}%"></i></div>
      <span class="level-value mono">${ambienceVolumeText()}</span>
    </div>`;
}

/** S'entend tout de suite. La barre bouge sur place : la redessiner la ferait lâcher à la souris */
export function setAmbienceVolume(percent: number) {
  setPref('ambience_volume', Math.round(Math.max(0, Math.min(100, percent))));
  applyAmbienceVolume();
  document.querySelectorAll<HTMLElement>('[data-ambience-volume]').forEach((el) => {
    el.setAttribute('aria-valuenow', String(prefs.ambience_volume));
    el.querySelector<HTMLElement>('i')!.style.width = `${prefs.ambience_volume}%`;
    el.querySelector<HTMLElement>('.level-value')!.textContent = ambienceVolumeText();
  });
}

/** Gauche et droite, à la manette ou au clavier. Faux pour un autre bouton */
export function nudgeAmbienceVolume(action: string) {
  const step = { left: -VOLUME_STEP, right: VOLUME_STEP }[action];
  if (step) setAmbienceVolume(prefs.ambience_volume + step);
  return Boolean(step);
}

export const dragAmbienceVolume = (e: PointerEvent) => dragLevel(e, '[data-ambience-volume]', setAmbienceVolume);

/** Une barre qui suit la souris. `set` reçoit un pourcentage de sa largeur */
export function dragLevel(e: PointerEvent, selector: string, set: (percent: number) => void) {
  const slider = (e.target as HTMLElement).closest<HTMLElement>(selector);
  if (!slider) return;
  e.preventDefault();
  const track = slider.querySelector<HTMLElement>('.level-track');
  // Mesurée à chaque fois : régler les marges de la télé déplace la barre elle-même
  const follow = (ev: PointerEvent) => {
    const { left, width } = track!.getBoundingClientRect();
    set(((ev.clientX - left) / width) * 100);
  };
  // Relâchée hors du panneau des Réglages, la souris ne doit pas le fermer
  slider.setPointerCapture(e.pointerId);
  const release = () => {
    slider.removeEventListener('pointermove', follow);
    for (const end of ['pointerup', 'pointercancel']) slider.removeEventListener(end, release);
  };
  slider.addEventListener('pointermove', follow);
  for (const end of ['pointerup', 'pointercancel']) slider.addEventListener(end, release);
  follow(e);
}
