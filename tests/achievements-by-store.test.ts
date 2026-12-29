// Succès par jeu : une partie par boutique, les jeux de A à Z dans chacune
import assert from 'node:assert/strict';
import { after, beforeEach, test } from 'node:test';
import { settle, state } from './helpers.js';

const { getProfileSettings } = await import('../src/js/profile.js');
const { closeSettings, openSettings, renderSettings } = await import('../src/js/settings.js');

const game = (key: string, title: string, source: string, last_unlock = 0) => ({
  key, title, source, total: 10, unlocked: 1, percent: null, last_unlock, image: null, library_id: null
});
const show = (...games: ReturnType<typeof game>[]) => {
  state.achievements = { games, recent: [] } as never;
};
const category = () => getProfileSettings().find((c) => c.id === 'achievements')!;
/** « Steam: Celeste, Hades », comme à l'écran */
const parts = () => {
  const out: string[][] = [];
  for (const row of category().rows) {
    if (row.group) out.push([row.group]);
    out[out.length - 1].push(row.label);
  }
  return out.map(([group, ...titles]) => `${group}: ${titles.join(', ')}`);
};

beforeEach(() => {
  state.settings.pick = undefined as never;
});

after(() => setTimeout(() => process.exit(), 50));

test('Steam, Xbox et EA d’abord, puis les autres boutiques, les jeux de A à Z', () => {
  show(
    game('retro:1', 'Zelda', 'SNES', 90),
    game('ea:1', 'Titanfall 2', 'EA', 80),
    game('steam:1', 'Portal 2', 'Steam', 70),
    game('epic:1', 'Control', 'Epic Games', 60),
    game('xbox:1', 'Halo', 'Xbox', 50),
    game('steam:2', 'Écho', 'Steam', 40),
    game('steam:3', 'Portal 10', 'Steam', 30),
    game('steam:4', 'celeste', 'Steam', 20),
    game('xbox:2', 'Forza Horizon 5', 'Xbox', 10),
    game('retro:2', 'Metroid', 'NES', 5)
  );
  assert.deepEqual(parts(), [
    'Steam: celeste, Écho, Portal 2, Portal 10',
    'Xbox: Forza Horizon 5, Halo',
    'EA: Titanfall 2',
    'Epic Games: Control',
    'RetroAchievements: Metroid, Zelda'
  ]);
});

test('Une boutique nommée autrement par Playnite rejoint la sienne, une inconnue garde son nom', () => {
  show(
    game('playnite:1', 'Fortnite', 'Epic'),
    game('epic:1', 'Control', 'Epic Games'),
    game('playnite:2', 'Bully', 'Rockstar'),
    game('playnite:3', 'Astro Bot', 'PSN'),
    game('gog:1', 'Gwent', 'PlayStation')
  );
  assert.deepEqual(parts(), ['Epic Games: Control, Fortnite', 'PlayStation: Astro Bot, Gwent', 'Rockstar: Bully']);
});

test('La boutique n’est plus répétée sous chaque jeu, la console des jeux rétro reste', () => {
  show(game('steam:1', 'Portal 2', 'Steam'), game('retro:1', 'Zelda', 'SNES'));
  assert.deepEqual(category().rows.map((r) => r.hint || ''), ['', 'SNES']);
});

test('Le reste de Vesper garde l’ordre des derniers succès', () => {
  show(game('steam:1', 'Portal 2', 'Steam', 9), game('steam:2', 'Celeste', 'Steam', 1));
  getProfileSettings();
  assert.deepEqual(state.achievements!.games.map((g) => g.title), ['Portal 2', 'Celeste']);
});

test('À l’arrivée d’autres jeux, le titre de la boutique passe à la nouvelle première ligne', async () => {
  show(game('steam:1', 'Portal 2', 'Steam'));
  openSettings('profile');
  await settle();
  show(game('steam:1', 'Portal 2', 'Steam'));
  state.settings.category = getProfileSettings().findIndex((c) => c.id === 'achievements');
  renderSettings();
  const titles = () => [...document.getElementById('settingsRows')!.querySelectorAll<HTMLElement>('.set-row')].map((el) => el.dataset.group || '');
  assert.deepEqual(titles(), ['Steam']);
  show(game('steam:1', 'Portal 2', 'Steam'), game('steam:2', 'Celeste', 'Steam'));
  renderSettings();
  assert.deepEqual(titles(), ['Steam', '']);
  show(game('steam:1', 'Portal 2', 'Steam'));
  renderSettings();
  assert.deepEqual(titles(), ['Steam']);
  closeSettings();
});
