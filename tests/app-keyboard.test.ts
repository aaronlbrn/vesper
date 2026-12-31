// Le clavier affiché par-dessus Stremio, Netflix… : une page à part, que Rust ouvre et pilote
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import { JSDOM } from 'jsdom';
import type { View } from '../src/js/backend-types.js';

const html = readFileSync(new URL('../src/keyboard.html', import.meta.url), 'utf8');
const { window } = new JSDOM(html, { url: 'http://tauri.localhost/keyboard.html', pretendToBeVisual: true });
const sent: any[] = [];
let listener: any;
let ready: any = null;
window.__TAURI__ = {
  core: {
    invoke: (async (cmd: string, args: any) => {
      if (cmd === 'app_keyboard_ready') return ready;
      assert.equal(cmd, 'app_keyboard_input');
      sent.push(args.input);
    }) as never
  },
  event: { listen: async (name, run) => (assert.equal(name, 'vesper://app-keyboard'), (listener = run), () => {}) }
};
globalThis.window = window as never;
globalThis.document = window.document;
for (const name of ['glyphs', 'keyboard', 'app-keyboard']) await import(`../src/js/${name}.js?page`);
const settle = () => new Promise((resolve) => setTimeout(resolve, 10));
await settle();

const VIEW = { lang: 'fr', button_style: 'auto', brand: 'playstation' };
const act = (...actions: string[]) => actions.forEach((action) => listener({ payload: { action } }));
const open = (view?: Partial<View>) => listener({ payload: { action: 'open', ...VIEW, ...view } });
const take = () => sent.splice(0);
const shown = () => window.document.querySelector<HTMLElement>('.vesper-keyboard')?.classList.contains('open') === true;
const focused = () => window.document.querySelector<HTMLElement>('.vk-key.focused-row')!.textContent;

test('les touches ne portent un nom français qu’en français', () => {
  const names = () => [...window.document.querySelectorAll<HTMLElement>('.vk-key')].map((k) => k.getAttribute('aria-label')).filter(Boolean);
  open();
  act('rt');
  assert.ok(names().includes('Arobase'));
  act('cancel');
  open({ lang: 'en' });
  act('rt');
  assert.ok(!names().includes('Arobase'), 'le lecteur d’écran lit « @ » dans sa langue');
  act('cancel');
  take();
});

test('chaque lettre part tout de suite vers l’application', () => {
  open();
  assert.equal(shown(), true);
  assert.equal(focused(), 'a');
  act('confirm', 'right', 'confirm', 'north', 'west');
  assert.deepEqual(take(), [{ text: 'a' }, { text: 'z' }, { text: ' ' }, { key: 'backspace' }]);
});

test('Effacer marche aussi sur un texte que le clavier n’a pas écrit', () => {
  open();
  act('west', 'west');
  assert.deepEqual(take(), [{ key: 'backspace' }, { key: 'backspace' }]);
});

test('L2 passe en majuscules, et l’aide du bas le dit', () => {
  open();
  act('lt', 'confirm');
  assert.deepEqual(take(), [{ text: 'A' }]);
  const hint = window.document.querySelector<HTMLElement>('.vk-foot .vk-hint')!;
  assert.equal(hint.dataset.press, 'lt');
  assert.equal(hint.querySelector<HTMLElement>('.pad-glyph')!.dataset.padBtn, 'lt');
});

test('R2 passe aux symboles, et l’aide du bas le dit', () => {
  open();
  act('rt', 'confirm');
  assert.notDeepEqual(take(), [{ text: 'a' }]);
  assert.equal(window.document.querySelectorAll<HTMLElement>('.vk-foot .vk-hint')[1].dataset.press, 'rt');
  act('cancel');
  take();
});

test('Options valide et ferme, Rond ferme sans valider', () => {
  open();
  act('menu');
  assert.deepEqual(take(), [{ key: 'enter' }]);
  assert.equal(shown(), false);
  open();
  act('cancel');
  assert.deepEqual(take(), [{ key: 'close' }]);
  assert.equal(shown(), false);
});

test('Vesper le ferme quand l’application n’est plus devant, sans rien écrire', () => {
  open();
  act('close');
  assert.equal(shown(), false);
  assert.deepEqual(take(), []);
});

test('la langue, la disposition et les boutons sont ceux de Vesper', () => {
  open({ lang: 'de' });
  assert.equal(window.document.querySelector<HTMLElement>('[data-vk-row="1"][data-vk-col="5"]')!.textContent, 'z');
  assert.match(window.document.querySelector<HTMLElement>('.vk-foot')!.textContent, /Löschen/);
  assert.ok(window.document.querySelectorAll<HTMLElement>('.vk-foot .pad-glyph svg').length >= 6);
});

test('ouvert pendant que la page chargeait : il apparaît une fois prêt', async () => {
  act('close');
  ready = VIEW;
  // Une deuxième copie de la page : TypeScript ne connaît que la première
  const late = '../src/js/app-keyboard.js?late';
  await import(late);
  await settle();
  assert.equal(shown(), true);
});
