/* Le geste qui garde un clip, dit avec les boutons de la manette. Sert aussi à la fenêtre des messages, sur le jeu */
import { t } from './i18n.js';

interface Buttons {
  create: string;
  l3: string;
  r3: string;
}

export const CLIP_GESTURES = ['double', 'hold', 'sticks'];

/** « Create deux fois » pour un clip, « Create gardé appuyé » pour une image */
export function captureWords(gesture: string | undefined, buttons: Buttons) {
  const kind = CLIP_GESTURES.includes(gesture!) ? gesture : 'double';
  const say = (which: string) => t(`clips.gesture.${which}`, { ...buttons });
  return { clip: say(kind!), image: say(kind === 'hold' ? 'double' : 'hold') };
}
