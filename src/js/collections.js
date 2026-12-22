/* Collections : rangées de l'accueil composées par l'utilisateur */
import { invokeBackend } from './backend.js';
import { showToast } from './feedback.js';
import { renderStage } from './home.js';
import { getIntlLocale, t } from './i18n.js';
import { state } from './state.js';

const formatGameCount = (n) =>
  t(n > 1 ? 'collections.game_count_many' : 'collections.game_count_one', {
    count: n.toLocaleString(getIntlLocale())
  });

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
  if (same) throw new Error(t('collections.exists', { name: same.name }));
  await save([...copy(), { id: `col-${Date.now().toString(36)}`, name, game_ids: gameIds }]);
  showToast(gameIds.length ? t('collections.added', { name }) : t('collections.created', { name }), false, { kind: 'success' });
}

async function renameCollection(id, name) {
  const list = copy();
  const target = list.find((c) => c.id === id);
  if (!target) return;
  if (!name) {
    const removed = { ...target, game_ids: [...target.game_ids] };
    await save(list.filter((c) => c.id !== id));
    showToast(t('collections.deleted', { name: removed.name }), false, {
      kind: 'success',
      actionLabel: t('common.cancel'),
      onAction: async () => {
        const current = copy();
        if (!current.some((c) => c.id === removed.id)) {
          await save([...current, removed]);
          showToast(t('collections.restored', { name: removed.name }), false, { kind: 'success' });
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
    label: t('settings.cat.collections'),
    note: t('collections.note'),
    rows: [
      ...state.collections.map((c) => ({
        label: c.name,
        hint: formatGameCount(c.game_ids.length),
        toggle: true,
        value: c.game_ids.includes(game.id),
        run: () => toggleInCollection(c.id, game.id).then(refresh)
      })),
      {
        id: 'new-collection',
        label: t('collections.new'),
        hint: t('collections.new_game_hint'),
        input: {
          ...NAME_INPUT,
          current: '',
          note: t('collections.new_game_note'),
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
      hint: t('collections.rename_or_delete'),
      text: formatGameCount(c.game_ids.length),
      input: {
        ...NAME_INPUT,
        current: c.name,
        note: t('collections.delete_note'),
        save: (name) => renameCollection(c.id, name)
      }
    })),
    {
      label: t('collections.new'),
      hint: t('collections.new_global_hint'),
      input: { ...NAME_INPUT, current: '', note: t('collections.new_global_note'), save: (name) => createCollection(name, []) }
    }
  ];
}
