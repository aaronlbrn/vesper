/* Les gestes qui gardent un clip ou prennent une capture : leur écriture dans les réglages, leurs mots, ce qui est refusé.
   Sert aussi à la fenêtre des messages, sur le jeu. Reconnus en jeu par capture_gesture.rs et hotkeys.rs */
import { t } from './i18n.js';
import type { GlobalProfile } from './types.js';

export type CaptureKind = 'clip' | 'image';
export type PadHow = 'tap' | 'twice' | 'hold';
export type Chosen = Partial<Pick<GlobalProfile, 'clip_pad' | 'screenshot_pad' | 'clip_keys' | 'screenshot_keys'>>;

export const PAD_FIELD = { clip: 'clip_pad', image: 'screenshot_pad' } as const;
export const KEYS_FIELD = { clip: 'clip_keys', image: 'screenshot_keys' } as const;
export const FIRST_GESTURES = { clip_pad: 'twice:create', screenshot_pad: 'hold:create', clip_keys: 'Ctrl+Alt+C', screenshot_keys: '' };

export const chosenGestures = (chosen: Chosen) => ({
  clip_pad: chosen.clip_pad || FIRST_GESTURES.clip_pad,
  screenshot_pad: chosen.screenshot_pad || FIRST_GESTURES.screenshot_pad,
  clip_keys: chosen.clip_keys ?? FIRST_GESTURES.clip_keys,
  screenshot_keys: chosen.screenshot_keys ?? FIRST_GESTURES.screenshot_keys
});

/** Le nom imprimé sur chaque bouton, dans l'ordre où l'on dit une combinaison */
export function padButtonNames(family: string): Record<string, string> {
  if (family === 'nintendo') return { ...printedNames(false), ...nintendoNames() };
  return printedNames(family === 'playstation');
}

const nintendoNames = () => ({
  create: t('padhelp.nintendo.create'),
  menu: t('padhelp.nintendo.menu'),
  guide: t('padhelp.nintendo.guide'),
  lb: 'L',
  lt: 'ZL',
  l3: 'L3',
  rb: 'R',
  rt: 'ZR',
  r3: 'R3',
  west: 'Y',
  north: 'X'
});

function printedNames(ps: boolean): Record<string, string> {
  return {
    create: ps ? 'Create' : t('padhelp.xbox.create'),
    menu: ps ? 'Options' : 'Menu',
    touchpad: t('padtest.touchpad'),
    mute: t('padtest.mute'),
    guide: t(ps ? 'padhelp.ps.guide' : 'padhelp.xbox.guide'),
    lb: ps ? 'L1' : 'LB',
    lt: ps ? 'L2' : 'LT',
    l3: ps ? 'L3' : 'LS',
    rb: ps ? 'R1' : 'RB',
    rt: ps ? 'R2' : 'RT',
    r3: ps ? 'R3' : 'RS',
    dpad_up: '↑',
    dpad_down: '↓',
    dpad_left: '←',
    dpad_right: '→',
    confirm: ps ? t('padhelp.ps.confirm') : 'A',
    cancel: ps ? t('padhelp.ps.cancel') : 'B',
    west: ps ? t('padhelp.ps.west') : 'X',
    north: ps ? t('padhelp.ps.north') : 'Y'
  };
}

const ORDER = ['create', 'menu', 'touchpad', 'mute', 'guide', 'lb', 'lt', 'l3', 'rb', 'rt', 'r3', 'dpad_up', 'dpad_down', 'dpad_left', 'dpad_right', 'confirm', 'cancel', 'west', 'north'];

export const inOrder = (buttons: Iterable<string>) => [...buttons].sort((a, b) => ORDER.indexOf(a) - ORDER.indexOf(b));
export const writePad = (how: PadHow, buttons: Iterable<string>) => `${how}:${inOrder(buttons).join('+')}`;

function readPad(gesture: string) {
  const [how, buttons = ''] = gesture.split(':');
  return { how: how as PadHow, buttons: buttons.split('+').filter(Boolean) };
}

/** « Create deux fois », « L3 + R3 gardés appuyés » */
export function padWords(gesture: string, family: string) {
  const { how, buttons } = readPad(gesture);
  const names = padButtonNames(family);
  const said = buttons.map((b) => names[b] || b).join(' + ');
  if (how === 'tap') return said;
  return t(how === 'twice' ? 'clips.gesture.twice' : buttons.length > 1 ? 'clips.gesture.hold_many' : 'clips.gesture.hold', { buttons: said });
}

/** « Ctrl + Maj + S » */
export const keysWords = (keys: string) =>
  keys
    .split('+')
    .map((key) => (key === 'Ctrl' ? t('keys.ctrl') : key === 'Shift' ? t('keys.shift') : key))
    .join(' + ');

/** Les deux gestes, à la manette puis au clavier */
export function captureWords(profile: Chosen, family: string) {
  const chosen = chosenGestures(profile);
  return {
    clip: padWords(chosen.clip_pad, family),
    image: padWords(chosen.screenshot_pad, family),
    keys: keysWords(chosen.clip_keys),
    imageKeys: keysWords(chosen.screenshot_keys)
  };
}

/** « Create deux fois · Ctrl + Alt + C » */
export function gestureText(kind: CaptureKind, profile: Chosen, family: string) {
  const words = captureWords(profile, family);
  return (kind === 'clip' ? [words.clip, words.keys] : [words.image, words.imageKeys]).filter(Boolean).join(' · ');
}

const other = (kind: CaptureKind): CaptureKind => (kind === 'clip' ? 'image' : 'clip');
/** Peu de jeux s'en servent seuls */
const QUIET = ['create', 'touchpad', 'mute'];
const RARE_TOGETHER = [...QUIET, 'menu', 'l3', 'r3'];

/** Ce qui empêche ce geste, sinon ce qu'il faut savoir avant de le garder. Des clés de texte */
export function checkPad(kind: CaptureKind, gesture: string, profile: Chosen): { bad?: string; warn?: string } {
  const { buttons } = readPad(gesture);
  const has = (...names: string[]) => names.every((name) => buttons.includes(name));
  if (has('guide')) return { bad: 'gesture.bad_guide' };
  if (has('lb', 'rb', 'menu') || (has('menu', 'cancel') && buttons.length === 2)) return { bad: 'gesture.bad_vesper' };
  if (chosenGestures(profile)[PAD_FIELD[other(kind)]] === gesture) return { bad: 'gesture.bad_same' };
  // View seul ouvre la carte ou les scores de beaucoup de jeux, et Create y joue le même rôle
  if (gesture === 'tap:create') return { warn: 'gesture.warn_game' };
  const calm = buttons.length > 1 ? RARE_TOGETHER : QUIET;
  return buttons.some((b) => calm.includes(b)) ? {} : { warn: 'gesture.warn_game' };
}

const MODIFIERS = ['Ctrl', 'Alt', 'Shift'];

export function checkKeys(kind: CaptureKind, keys: string, profile: Chosen & { global_hotkeys_enabled?: boolean }): { bad?: string; warn?: string } {
  const held = keys.split('+').filter((key) => MODIFIERS.includes(key));
  const key = keys.split('+').at(-1)!;
  const isFunction = /^F([1-9]|1[0-2])$/.test(key);
  if (!isFunction && !/^[A-Z0-9]$/.test(key)) return { bad: 'gesture.bad_key' };
  if (key === 'F4' && held.includes('Alt')) return { bad: 'gesture.bad_close' };
  if (!isFunction && !held.includes('Ctrl') && !held.includes('Alt')) return { bad: 'gesture.bad_letter' };
  if (['Ctrl+Alt+T', 'Ctrl+Alt+B'].includes(keys)) return { bad: 'gesture.bad_vesper' };
  if (chosenGestures(profile)[KEYS_FIELD[other(kind)]] === keys) return { bad: 'gesture.bad_same' };
  if (profile.global_hotkeys_enabled === false) return { warn: 'gesture.warn_off' };
  return held.length > 1 ? {} : { warn: 'gesture.warn_keys' };
}

/** Une touche du clavier, écrite comme le moteur la lit. Vide : Ctrl, Alt ou Maj attendent la suite */
export function writeKeys(e: Pick<KeyboardEvent, 'key' | 'keyCode' | 'ctrlKey' | 'altKey' | 'shiftKey' | 'metaKey'>): string {
  if (['Control', 'Alt', 'AltGraph', 'Shift', 'Meta'].includes(e.key)) return '';
  // Le numéro de la touche ne change ni avec Maj ni avec AltGr, contrairement à ce qu'elle écrit
  const code = e.keyCode;
  const isLetter = (code >= 65 && code <= 90) || (code >= 48 && code <= 57);
  const key = code >= 112 && code <= 123 ? `F${code - 111}` : isLetter && !e.metaKey ? String.fromCharCode(code) : '?';
  return [e.ctrlKey && 'Ctrl', e.altKey && 'Alt', e.shiftKey && 'Shift', key].filter(Boolean).join('+');
}
