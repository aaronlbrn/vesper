/* Collections : rangées de l'accueil composées par l'utilisateur */
import { invokeBackend } from './backend.js';
import { showToast } from './feedback.js';
import { plural } from './format.js';
import { renderStage } from './home.js';
import { state } from './state.js';

async function save(collections) {
  const saved = await invokeBackend('save_collections', { collections });
  state.collections = saved || collections;
  renderStage();
}

const copy = () => state.collections.map((c) => ({ ...c, game_ids: [...c.game_ids] }));

const NAME_INPUT = { maxLength: 40 };

async function createCollection(name, gameIds) {
  if (!name) return;
  const same = state.collections.find((c) => c.name.toLowerCase() === name.toLowerCase());
  if (same) throw new Error(`La collection « ${same.name} » existe déjà.`);
  await save([...copy(), { id: `col-${Date.now().toString(36)}`, name, game_ids: gameIds }]);
  showToast(gameIds.length ? `Ajouté à « ${name} ».` : `Collection « ${name} » créée. Ajoutez-y des jeux depuis leurs Options.`);
}

async function renameCollection(id, name) {
  const list = copy();
  const target = list.find((c) => c.id === id);
  if (!target) return;
  if (!name) {
    const removed = { ...target, game_ids: [...target.game_ids] };
    await save(list.filter((c) => c.id !== id));
    showToast(`Collection « ${removed.name} » supprimée. Vos jeux sont toujours là.`, false, {
      actionLabel: 'Annuler',
      onAction: async () => {
        const current = copy();
        if (!current.some((c) => c.id === removed.id)) {
          await save([...current, removed]);
          showToast(`Collection « ${removed.name} » restaurée.`);
        }
      }
    });
    return;
  }
  target.name = name;
  await save(list);
}

async function toggleInCollection(id, gameId) {
  const list = copy();
  const target = list.find((c) => c.id === id);
  if (!target) return;
  if (target.game_ids.includes(gameId)) target.game_ids = target.game_ids.filter((g) => g !== gameId);
  else target.game_ids.push(gameId);
  await save(list);
}

/** Options d'un jeu : dans quelles collections il est */
export function getGameCollectionSettings(game, refresh) {
  return {
    label: 'Collections',
    note: 'Chaque collection devient une rangée de l’accueil.',
    rows: [
      ...state.collections.map((c) => ({
        label: c.name,
        hint: plural(c.game_ids.length, 'jeu').replace('jeus', 'jeux'),
        toggle: true,
        value: c.game_ids.includes(game.id),
        run: () => toggleInCollection(c.id, game.id).then(refresh)
      })),
      {
        id: 'new-collection',
        label: 'Nouvelle collection',
        hint: 'Ce jeu y sera ajouté',
        input: {
          ...NAME_INPUT,
          current: '',
          note: 'Par exemple « Pokémon », « À deux » ou « À finir ».',
          save: (name) => createCollection(name, [game.id])
        }
      }
    ]
  };
}

/** Réglages : renommer ou supprimer */
export function getCollectionRows() {
  return [
    ...state.collections.map((c) => ({
      label: c.name,
      hint: 'Renommer ou supprimer',
      text: plural(c.game_ids.length, 'jeu').replace('jeus', 'jeux'),
      input: {
        ...NAME_INPUT,
        current: c.name,
        note: 'Laissez vide pour supprimer la collection. Les jeux restent dans Vesper.',
        save: (name) => renameCollection(c.id, name)
      }
    })),
    {
      label: 'Nouvelle collection',
      hint: 'Les jeux s’y ajoutent depuis leurs Options',
      input: { ...NAME_INPUT, current: '', note: 'Par exemple « Pokémon » ou « À deux ».', save: (name) => createCollection(name, []) }
    }
  ];
}
