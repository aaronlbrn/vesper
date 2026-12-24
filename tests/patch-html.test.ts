// Redessiner en place : même résultat qu'un redessin complet, en gardant ce qui n'a pas changé
import assert from 'node:assert/strict';
import { after, test } from 'node:test';
import { emit, errors, replies, settle, state } from './helpers.js';

after(() => setTimeout(() => process.exit(), 50));

const { patchHtml } = await import('../src/js/patch-html.js');
const { openGameHub, renderGameHub } = await import('../src/js/game-hub.js');
const { openQuickMenu, renderQuickMenu, showQuickPage, closeQuickMenu } = await import('../src/js/quick-menu.js');
const $ = (selector: string) => document.querySelector<HTMLElement>(selector);

test('le résultat est toujours celui d’un redessin complet', () => {
  const steps = [
    '<p>un</p>',
    '<p class="a">un</p> texte <b data-clip-id="1">x</b>',
    '<b data-clip-id="2">y</b><b data-clip-id="1">x</b>',
    'texte seul',
    '<ul><li>1</li><li>2</li><li>3</li></ul><!-- note -->',
    '<ul><li>1</li><li hidden>3</li></ul><svg viewBox="0 0 1 1"><path d="M0 0"/></svg>',
    '<svg viewBox="0 0 2 2" class="s"><path d="M1 1"/><g></g></svg><ul></ul>',
    '',
    '<input data-edit="note" value="a"><img src="x.png" alt="">'
  ];
  const el = document.createElement('div');
  const plain = document.createElement('div');
  // Chaque étape après chaque autre
  for (const from of steps) {
    for (const to of steps) {
      patchHtml(el, from);
      patchHtml(el, to);
      plain.innerHTML = to;
      assert.equal(el.innerHTML, plain.innerHTML, `${from} → ${to}`);
    }
  }
});

test('ce qui n’a pas changé reste le même élément, avec sa saisie et la classe du choix', () => {
  const el = document.createElement('div');
  const html = (extra: string) => `${extra}<img src="x.png"><input data-edit="note"><button data-hub-action="play">Jouer</button>`;
  patchHtml(el, html(''));
  const before = [...el.children] as HTMLElement[];
  (before[1] as HTMLInputElement).value = 'en cours de frappe';
  before[2].classList.add('nav-focus');
  patchHtml(el, html('<p>nouveau</p>'), 'nav-focus');
  assert.deepEqual([...el.children].slice(1), before);
  assert.equal((before[1] as HTMLInputElement).value, 'en cours de frappe');
  assert.ok(before[2].classList.contains('nav-focus'));
  patchHtml(el, html(''));
  assert.equal(el.querySelector('.nav-focus'), null, 'sans la nommer, la classe part');
});

test('dans la page d’un jeu et le Centre de contrôle, une réponse tardive ne refait pas les images', async () => {
  const game = state.games[0];
  game.hero_data_url = 'http://vesper-art.localhost/hero';
  game.logo_data_url = 'http://vesper-art.localhost/logo';
  openGameHub(game.id);
  await settle();
  const parts = () => ['.hub-backdrop img', '.hub-logo', '.hub-shell', '#gameHub [data-hub-action="play"]'].map($);
  const shown = parts();
  assert.ok(shown.every(Boolean));
  game.details = { ...game.details, description: 'Arrivée après coup', genres: ['Action'] } as never;
  renderGameHub();
  assert.deepEqual(parts(), shown);
  assert.match($('.hub-description')!.textContent!, /après coup/);

  replies.get_volume = null;
  openQuickMenu(game.title);
  await settle();
  const card = $('#quickMenuItems [data-quick-card]');
  const icons = [...document.querySelectorAll('#quickMenuDock button')];
  emit('vesper://power-timer', { action: 'sleep', until: 'minutes', seconds_left: 1800 });
  renderQuickMenu();
  assert.equal($('#quickMenuItems [data-quick-card]'), card);
  assert.deepEqual([...document.querySelectorAll('#quickMenuDock button')], icons);
  emit('vesper://power-timer', null);
  // Une autre page est un autre contenu : elle arrive avec son animation
  showQuickPage('power');
  const row = $('#quickMenuItems .quick-row');
  showQuickPage('timer');
  assert.notEqual($('#quickMenuItems .quick-row'), row);
  closeQuickMenu();
});

test('aucune erreur dans l’interface', () => assert.deepEqual(errors, []));
