/* Choisir le geste d'un clip ou d'une capture : on le fait, Vesper le reconnaît et le garde.
   Tant qu'il écoute, les boutons et les raccourcis ne font rien d'autre (pad_test.rs) */
import { invokeBackend } from './backend.js';
import { KEYS_FIELD, PAD_FIELD, checkKeys, checkPad, gestureText, inOrder, keysWords, padButtonNames, padWords, writeKeys, writePad } from './clip-gesture.js';
import type { CaptureKind } from './clip-gesture.js';
import { refreshClipStatus } from './clips.js';
import { padFamily, padHintsHtml } from './controller-help.js';
import { feedback, refreshGlyphs, setUsingPad, showToast, withFeedback } from './feedback.js';
import { capitalize, escapeHtml } from './format.js';
import { t } from './i18n.js';
import { wakeUp } from './idle.js';
import { loopStep } from './navigation.js';
import { isPadNeeded } from './pad-test.js';
import { hasTauri, state } from './state.js';
import type { PadState } from './backend-types.js';
import type { PadBrand } from './types.js';

const ASK_MS = 1000; // le moteur rend la manette sans nouvelles pendant quatre secondes
const GIVE_UP_MS = 10_000;
// Les mêmes durées que dans capture_gesture.rs
const HOLD_MS = 900;
const HOLD_TOGETHER_MS = 500;
const TAP_MS = 350;
const PULLED = 0.55;
const LET_GO = 0.3;

const BUTTONS = ['create', 'menu', 'touchpad', 'mute', 'guide', 'lb', 'rb', 'l3', 'r3', 'dpad_up', 'dpad_down', 'dpad_left', 'dpad_right', 'confirm', 'cancel', 'west', 'north'] as const;

/** Reconnaît un geste dans ce que dit la manette. `pressed` : ce qui est enfoncé, pour l'écran */
export function padRecorder(done: (gesture: string) => void, wait = (run: () => void, ms: number) => setTimeout(run, ms)) {
  let down = new Set<string>();
  let ignored: Set<string> | null = null; // enfoncés avant l'écran : ils ne comptent pas tant qu'on ne les relâche pas
  let since = 0;
  let first: string | null = null; // un premier appui bref : un deuxième vient peut-être
  let timer: ReturnType<typeof setTimeout> | null = null;
  let over = false;

  const finish = (gesture: string) => {
    over = true;
    clearTimeout(timer!);
    done(gesture);
  };

  function released(ms: number) {
    const buttons = [...down];
    if (buttons.length > 1) return finish(writePad(ms >= HOLD_TOGETHER_MS ? 'hold' : 'tap', buttons));
    if (ms >= HOLD_MS) return finish(writePad('hold', buttons));
    if (ms > TAP_MS) return finish(writePad('tap', buttons));
    first = buttons[0];
    timer = wait(() => first && !over && finish(writePad('tap', [first])), TAP_MS);
  }

  return {
    pressed: () => inOrder(down),
    hear(pad: PadState, now: number) {
      if (over) return;
      const pull = (name: 'lt' | 'rt') => pad.connected && pad[name] >= (down.has(name) || ignored?.has(name) ? LET_GO : PULLED);
      const all = new Set<string>(pad.connected ? BUTTONS.filter((name) => pad[name]) : []);
      if (pull('lt')) all.add('lt');
      if (pull('rt')) all.add('rt');
      ignored = ignored ? new Set([...ignored].filter((name) => all.has(name))) : new Set(all);
      const next = new Set([...all].filter((name) => !ignored!.has(name)));
      if (!pad.connected) {
        [down, first] = [new Set(), null];
        clearTimeout(timer!);
        return;
      }
      if ([...down].some((name) => !next.has(name))) {
        released(now - since);
        // Les doigts qui restent ne commencent pas un autre geste
        next.forEach((name) => ignored!.add(name));
        down = new Set();
        return;
      }
      if (next.size === down.size) return;
      since = now;
      down = next;
      if (first) {
        clearTimeout(timer!);
        if (down.size === 1 && down.has(first)) return finish(writePad('twice', [first]));
        first = null;
      }
    },
    stop() {
      over = true;
      clearTimeout(timer!);
    }
  };
}

let recorder: ReturnType<typeof padRecorder> | null = null;
let asking: ReturnType<typeof setInterval> | null = null;
let givingUp: ReturnType<typeof setTimeout> | null = null;
let kept: () => void = () => {};
let heldKeys = '';

const el = () => document.getElementById('gestureScreen')!;

function ask() {
  if (isPadNeeded()) closeGesture();
  else invokeBackend('pad_test', { on: true, gesture: true }).catch(() => {});
}

function waitLonger() {
  clearTimeout(givingUp!);
  givingUp = setTimeout(closeGesture, GIVE_UP_MS);
}

function stopListening() {
  clearInterval(asking!);
  clearTimeout(givingUp!);
  recorder?.stop();
  [asking, givingUp, recorder] = [null, null, null];
  invokeBackend('pad_test', { on: false }).catch(() => {});
}

function listen() {
  Object.assign(state.gesture!, { found: null, bad: '', warn: '', focus: 0 });
  heldKeys = '';
  recorder = padRecorder((gesture) => found({ pad: gesture }));
  asking = setInterval(ask, ASK_MS);
  waitLonger();
  render();
  ask();
}

function found(gesture: { pad?: string; keys?: string }) {
  const now = state.gesture;
  if (!now || now.found) return;
  stopListening();
  const { bad = '', warn = '' } = gesture.pad ? checkPad(now.kind, gesture.pad, state.globalProfile) : checkKeys(now.kind, gesture.keys!, state.globalProfile);
  Object.assign(now, { found: gesture, bad, warn, focus: 0 });
  feedback(bad ? 'error' : 'confirm');
  render();
}

/** `then` : ce qu'il faut redessiner derrière une fois le geste gardé */
export function openGesture(kind: CaptureKind, then: () => void) {
  closeGesture();
  kept = then;
  state.gesture = { kind, found: null, bad: '', warn: '', focus: 0 };
  listen();
  el().classList.add('open');
  // Au premier démarrage, rien n'a encore demandé si le bouton Partager se lit sur ce PC
  if (!state.clipStatus) refreshClipStatus().then(() => state.gesture && render());
}

export function closeGesture() {
  if (!state.gesture) return;
  if (!state.gesture.found) stopListening();
  state.gesture = null;
  el().classList.remove('open');
}

async function keep() {
  const { kind, found: gesture } = state.gesture!;
  const gp = state.globalProfile;
  const field = gesture!.pad ? PAD_FIELD[kind] : KEYS_FIELD[kind];
  const before = gp[field];
  gp[field] = gesture!.pad || gesture!.keys;
  closeGesture();
  if (hasTauri) {
    try {
      await invokeBackend('save_global_profile', { profile: gp });
    } catch (err) {
      gp[field] = before;
      showToast(String(err), true);
      kept();
      return;
    }
  }
  showToast(`${t('gesture.saved')} · ${gestureText(kind, gp, padFamily())}`, false, { kind: 'success' });
  kept();
}

function choices() {
  const { found: gesture, bad } = state.gesture!;
  const cancel = { label: t('common.cancel'), run: closeGesture };
  if (!gesture) return [cancel];
  return [...(bad ? [] : [{ label: t('gesture.keep'), run: keep }]), { label: t('gesture.again'), run: listen }, cancel];
}

/** Les touches et boutons, un par case ; puis ce qui se dit autour */
function shown() {
  const { found: gesture } = state.gesture!;
  if (gesture?.pad) return capitalize(padWords(gesture.pad, padFamily()));
  // Une touche inconnue n'a pas de nom à montrer
  if (gesture?.keys) return keysWords(gesture.keys).replace(/(^| \+ )\?$/, '');
  if (heldKeys) return keysWords(heldKeys);
  const names = padButtonNames(padFamily());
  return (recorder?.pressed() || []).map((name) => names[name]).join(' + ');
}

/** Windows ne le donne pas avec les autres boutons : l'essayer ici ne ferait rien */
const hasShareButton = () => padFamily() === 'xbox' && Boolean(state.clipStatus?.share_button);

function render() {
  const now = state.gesture!;
  const live = shown();
  const note = now.bad || now.warn || (now.found ? '' : 'gesture.ask_sub');
  el().innerHTML = `<h2>${escapeHtml(t(`gesture.${now.kind}`))}</h2>
    <p class="gesture-ask">${now.found ? '' : escapeHtml(t('gesture.ask'))}</p>
    <p class="gesture-live ${now.found ? 'is-found' : ''} ${now.bad ? 'is-bad' : ''}" aria-live="polite">${live ? escapeHtml(live) : '<i></i><i></i><i></i>'}</p>
    <p class="gesture-note ${now.found ? 'is-said' : ''}" role="status">${note && escapeHtml(t(note))}</p>
    ${hasShareButton() ? `<p class="gesture-now">${escapeHtml(t('gesture.share'))}</p>` : ''}
    <p class="gesture-now">${escapeHtml(t('gesture.now', { gesture: gestureText(now.kind, state.globalProfile, padFamily()) }))}</p>
    <div class="setup-actions">${choices()
      .map(({ label }, i) => `<button type="button" class="${i || !now.found ? 'btn-secondary' : 'btn-play'} ${now.found && i === now.focus ? 'focused-row' : ''}" data-gesture="${i}">${escapeHtml(label)}</button>`)
      .join('')}</div>
    <footer class="gesture-hints">${now.found ? padHintsHtml([['confirm', escapeHtml(t('settings.choose'))], ['cancel', escapeHtml(t('common.cancel'))]]) : ''}</footer>`;
  el().querySelectorAll<HTMLElement>('[data-gesture]').forEach((btn) => {
    btn.onclick = () => withFeedback('confirm', () => choices()[Number(btn.dataset.gesture)]?.run());
  });
  refreshGlyphs();
}

/** Ce que la manette vient de dire */
export function gesturePad(pad: PadState) {
  if (!state.gesture || !recorder) return;
  if (pad.connected) {
    state.detectedPadBrand = pad.brand as PadBrand;
    setUsingPad(true);
  }
  const before = recorder.pressed().join();
  recorder.hear(pad, performance.now());
  if (!recorder || recorder.pressed().join() === before) return;
  wakeUp();
  waitLonger();
  render();
}

/** Un raccourci que Vesper a déjà : Windows le donne au moteur, pas à la page */
export const gestureShortcut = (keys: string) => found({ keys });

export function gestureKey(e: KeyboardEvent) {
  const now = state.gesture!;
  e.preventDefault();
  if (e.repeat) return;
  if (e.key === 'Escape') return withFeedback('cancel', closeGesture);
  if (now.found) {
    const action = { Enter: 'confirm', ' ': 'confirm', Backspace: 'cancel', ArrowLeft: 'left', ArrowUp: 'left', ArrowRight: 'right', ArrowDown: 'right' }[e.key];
    if (action) withFeedback(action, () => gestureAction(action));
    return;
  }
  const keys = writeKeys(e);
  if (keys) return found({ keys });
  gestureKeysHeld(e);
}

/** Ctrl, Alt et Maj se voient avant la dernière touche, et s'effacent une fois lâchés */
export function gestureKeysHeld(e: KeyboardEvent) {
  if (!state.gesture || state.gesture.found) return;
  const held = [e.ctrlKey && 'Ctrl', e.altKey && 'Alt', e.shiftKey && 'Shift'].filter(Boolean).join('+');
  if (held === heldKeys) return;
  heldKeys = held;
  waitLonger();
  render();
}

export function gestureAction(action: string) {
  const now = state.gesture!;
  if (action === 'cancel') return closeGesture();
  if (!now.found) return;
  const list = choices();
  const step = { left: -1, up: -1, right: 1, down: 1 }[action];
  if (step) {
    now.focus = loopStep(now.focus, step, list.length);
    render();
  } else if (action === 'confirm') list[now.focus]?.run();
}
