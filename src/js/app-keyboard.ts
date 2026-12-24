/* Clavier affiché par-dessus une application multimédia. pointer.rs lit la manette et envoie chaque appui ici ;
   ce qui est tapé repart vers app_keyboard.rs, qui l'écrit dans l'application. */
import type { View } from './backend-types.js';
import type { KeyboardKey } from './types.js';

const { core, event } = window.__TAURI__!;
const keyboard = window.VesperKeyboard;

const send = (input: KeyboardKey) => core.invoke('app_keyboard_input', { input }).catch(() => {});

function open({ lang, button_style: style, brand }: View) {
  document.documentElement.lang = lang;
  keyboard.open({
    onKey: send,
    onConfirm: () => send({ key: 'enter' }),
    onClose: () => send({ key: 'close' })
  });
  window.VesperGlyphs.applyAll(style, brand, true);
}

await event.listen('vesper://app-keyboard', ({ payload }) => {
  if (payload.action === 'open') open(payload as View);
  else if (payload.action === 'close') keyboard.close();
  else keyboard.handle(payload.action);
});
// Demandé pendant que cette page chargeait
const view = await core.invoke('app_keyboard_ready');
if (view) open(view);
