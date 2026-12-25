import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { after, beforeEach, test } from 'node:test';
import './helpers.js';

const js = (name: string) => import(`../src/js/${name}.js`);
const { pushNotification, closeNotification } = await js('notifications');
const read = (path: string) => readFileSync(new URL(`../${path}`, import.meta.url), 'utf8');
const css = read('src/notifications.css');
const stack = document.getElementById('notifStack')!;

after(() => setTimeout(() => process.exit(), 50));
beforeEach(() => {
  stack.innerHTML = '';
});

test('une seule ligne devient une pastille ; un détail ou une image, une carte', () => {
  const isLine = (notif: object) => pushNotification(stack, { title: 'Titre', ...notif })!.classList.contains('is-line');
  assert.equal(isLine({ kind: 'pad' }), true);
  assert.equal(isLine({ kind: 'pad', body: 'Manette 1' }), false);
  assert.equal(isLine({ kind: 'clip', thumb: 'http://vesper-clip.localhost/a.jpg' }), false);
});

test('une image qui ne charge pas laisse une icône, dans la bonne forme', () => {
  const card = pushNotification(stack, { kind: 'clip', title: 'Clip', thumb: 'http://vesper-clip.localhost/absent.jpg' })!;
  card.querySelector('img')!.dispatchEvent(new window.Event('error'));
  assert.ok(card.querySelector('.ps-notif-icon svg'));
  assert.equal(card.querySelector('.ps-notif-thumb'), null);
  assert.ok(card.classList.contains('is-line'));
});

test('quand un message part, celui du dessous glisse à sa place, sauf animations réduites', async () => {
  const slides: unknown[] = [];
  const add = (title: string, waits: string) => {
    const card = pushNotification(stack, { kind: 'error', title, until_closed: waits })!;
    Object.defineProperty(card, 'offsetTop', { get: () => [...stack.children].indexOf(card) * 60 });
    card.animate = ((frames: unknown) => slides.push(frames)) as never;
  };
  const leave = async () => {
    closeNotification(stack, 'a');
    await new Promise((resolve) => setTimeout(resolve, 260));
    assert.equal(stack.children.length, 1);
  };
  add('A', 'a');
  add('B', 'b');
  await leave();
  assert.deepEqual(slides, [[{ translate: '0 60px' }, { translate: '0 0' }]]);

  const { prefs } = await js('prefs');
  const before = prefs.motion;
  prefs.motion = 'reduced';
  stack.innerHTML = '';
  slides.length = 0;
  add('A', 'a');
  add('B', 'b');
  await leave();
  assert.deepEqual(slides, []);
  prefs.motion = before;
});

test('par-dessus un jeu : 1 rem vaut 1 % de l’écran, comme dans Vesper', () => {
  const share = Number(read('src-tauri/src/overlay.rs').match(/const WIDTH_SHARE: f64 = ([\d.]+);/)![1]);
  const vw = Number(css.match(/html\.is-overlay \{[^}]*font-size: calc\(100vw \/ (\d+)\)/)![1]);
  assert.equal(Math.round(share * 100), vw);
});

test('rien n’est flouté ni transparent : le jeu ne passe pas derrière le texte', () => {
  assert.doesNotMatch(css, /backdrop-filter/);
  assert.match(css, /\.high-contrast \.ps-notif/);
  assert.match(css, /\.reduced-motion \.ps-notif/);
});
