/* Options d'un jeu : ses arguments, un programme avant, un autre après (game_launch.rs) */
import { invokeBackend } from './backend.js';
import { showToast } from './feedback.js';
import { t } from './i18n.js';
import { proTag, requirePro } from './pro.js';
import { renderSettings } from './settings.js';
import { hasTauri, state } from './state.js';
import type { Game, SettingsRow } from './types.js';
import type { GameLaunchInfo } from './backend-types.js';

function keep(game: Game, launch: GameLaunchInfo | null) {
  if (!launch) return; // choix refermé sans rien prendre
  state.gameLaunch = { ...launch, id: game.id };
  if (state.settings.mode) renderSettings();
}

/** Seule la fenêtre de Windows choisit ce qui s'ouvrira : aucun chemin ne part d'ici */
async function change(game: Game, answer: Promise<GameLaunchInfo | null>) {
  try {
    keep(game, await answer);
  } catch (err) {
    showToast(String(err), true);
  }
}

const fileName = (path: string) => path.split('\\').pop()!;

function programRow(game: Game, after: boolean, path: string): SettingsRow[] {
  const when = after ? 'after' : 'before';
  return [
    {
      id: `launch_${when}`,
      label: proTag(t(`gameopt.launch.${when}`)),
      hint: t(`gameopt.launch.${when}_hint`),
      text: path ? fileName(path) : t('gameopt.launch.none'),
      run: () => requirePro() && change(game, invokeBackend('pick_game_program', { gameId: game.id, after }))
    },
    ...(path
      ? [
          {
            id: `launch_${when}_clear`,
            label: t(`gameopt.launch.${when}_clear`),
            hint: path,
            run: () => change(game, invokeBackend('clear_game_program', { gameId: game.id, after }))
          }
        ]
      : [])
  ];
}

export function getLaunchRows(game: Game): SettingsRow[] {
  if (!hasTauri) return [];
  const known = state.gameLaunch;
  if (!known || known.id !== game.id) {
    invokeBackend('game_launch', { gameId: game.id }).then(
      (launch) => keep(game, launch),
      () => {}
    );
    return [];
  }
  return [
    ...(known.takes_arguments
      ? [
          {
            id: 'launch_arguments',
            label: proTag(t('gameopt.launch.arguments')),
            hint: t('gameopt.launch.arguments_hint'),
            text: known.arguments || t('gameopt.launch.none'),
            input: {
              current: known.arguments,
              maxLength: 1000,
              note: t('gameopt.launch.arguments_note'),
              save: (value: string) => {
                if (value.trim() && !requirePro()) return;
                return change(game, invokeBackend('set_game_arguments', { gameId: game.id, arguments: value }));
              }
            }
          }
        ]
      : []),
    ...programRow(game, false, known.before),
    ...programRow(game, true, known.after)
  ];
}
