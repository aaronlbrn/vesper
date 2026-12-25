// Lance la vraie interface dans une page simulée, avec un faux Vesper (Rust) derrière
import { readFileSync } from 'node:fs';
import { JSDOM } from 'jsdom';
import type { Game } from '../src/js/types.js';

export const COLUMNS = 3;
/* Le faux Vesper répond ce que chaque test veut : ses réponses, souvent incomplètes, ne sont pas typées */
// eslint-disable-next-line @typescript-eslint/no-explicit-any
export type Loose = any;

export const calls: { cmd: string; args?: Loose }[] = [];
export const replies: Record<string, Loose> = {};
export const errors: string[] = [];
const listeners: Record<string, (event: { payload: unknown }) => unknown> = {};

const game = (id: string, extra?: Partial<Game>) => ({
  id,
  store_id: id.split(':')[0],
  store_name: id.split(':')[0],
  title: `Jeu ${id.split(':')[1]}`,
  last_played_unix: 0,
  ...extra
});

const games = [
  game('steam:1', { last_played_unix: 500 }),
  ...[2, 3, 4, 5, 6, 7].map((n) => game(`steam:${n}`)),
  game('gog:8'),
  game('emu-snes:9')
];

const { version } = JSON.parse(readFileSync(new URL('../package.json', import.meta.url), 'utf8'));
const html = readFileSync(new URL('../src/index.html', import.meta.url), 'utf8');
const { window } = new JSDOM(html, { url: 'http://tauri.localhost/', pretendToBeVisual: true });

const realStyle = window.getComputedStyle.bind(window);
window.getComputedStyle = (el) =>
  (el.id === 'gameRail'
    ? { gridTemplateColumns: Array(COLUMNS).fill('1fr').join(' '), getPropertyValue: () => '10' }
    : realStyle(el)) as never;
const proto = window.Element.prototype;
proto.animate = () => ({ cancel() {}, finished: Promise.resolve() as never }) as never;
proto.getAnimations = () => [];
proto.scrollTo = () => {};
proto.scrollIntoView = () => {};

replies.get_bootstrap_state = {
  library: { games, stores: ['steam', 'gog', 'emu-snes'].map((id) => ({ id, name: id, count: 1 })) },
  hardware: { displays: [], audio_outputs: [], xinput_controllers: 1 },
  settings: { global_profile: { setup_completed: true, menu_sounds: false, last_seen_version: version }, favorite_game_ids: ['steam:3'] },
  pro: { active: true, edition: 'pro', key_hint: '••••-TEST', issued: '2026-12-25' },
  emulation_systems: []
};
replies.game_updates = [];
replies.clips_list = [];

window.localStorage.setItem('vesper.prefs', JSON.stringify({ boot: false, ambience: false }));

window.__TAURI__ = {
  core: {
    invoke: (async (cmd: string, args: any) => {
      calls.push({ cmd, args });
      if (cmd === 'log_frontend_error') errors.push(args.message);
      const reply = replies[cmd];
      return typeof reply === 'function' ? reply(args) : (reply ?? null);
    }) as never
  },
  event: { listen: async (name, run) => ((listeners[name] = run as never), () => {}) }
};

for (const name of ['window', 'document', 'localStorage', 'sessionStorage', 'getComputedStyle', 'requestAnimationFrame', 'cancelAnimationFrame']) {
  (globalThis as Loose)[name] = name === 'window' ? window : typeof window[name] === 'function' && name !== 'getComputedStyle'
    ? window[name].bind(window)
    : window[name];
}
globalThis.MutationObserver = window.MutationObserver;
Object.defineProperty(globalThis, 'navigator', { value: window.navigator, configurable: true });

const js = (name: string) => import(new URL(`../src/js/${name}.js`, import.meta.url).href);
for (const name of ['glyphs', 'keyboard', 'sounds', 'app']) await js(name);
export const { state }: typeof import('../src/js/state.js') = await js('state');
export const { dispatchControllerAction }: typeof import('../src/js/controller.js') = await js('controller');
export const { nextCardIndex }: typeof import('../src/js/navigation.js') = await js('navigation');
export const format: typeof import('../src/js/format.js') = await js('format');
export const settle = () => new Promise((resolve) => setTimeout(resolve, 30));
await settle();

export const emit = (name: string, payload?: unknown) => listeners[name]({ payload });
export const chosen = () => window.document.querySelector<HTMLElement>('#gameRail .poster.selected');

/** Un appui court : enfoncé puis relâché */
export function tap(action: string) {
  dispatchControllerAction(action, 'playstation');
  if (action === 'confirm' || action === 'cancel') dispatchControllerAction(`${action}_up`, 'playstation');
}

/** Appuie sur des boutons de la manette, assez lentement pour que rien ne soit pris pour un défilement */
export async function press(...actions: string[]) {
  for (const action of actions) {
    await new Promise((resolve) => setTimeout(resolve, 210));
    tap(action);
  }
}
