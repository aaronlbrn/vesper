/* Options d’un jeu */
import { getLaunchRows } from './game-launch.js';
import { getAdminRows } from './admin-access.js';
import { invokeBackend } from './backend.js';
import { GAME_STATUSES } from './constants.js';
import {
  audioOptions,
  availableRefreshRates,
  effectivePresetForGame,
  findAudioName,
  resolutionOptions
} from './displays.js';
import { DURATION_KINDS, durationsOf, igdbReady, saveOwnTime } from './durations.js';
import { saveEmulation } from './emulation.js';
import { getGameCollectionSettings } from './collections.js';
import { sayDone, showToast } from './feedback.js';
import { formatPlayed, formatRes, formatUnlockDate } from './format.js';
import { getGameMeta, getGameStatus, openGameHub, saveGameNote, setGameStatus } from './game-hub.js';
import { getGameRating, isFinished, setGameRating } from './game-meta.js';
import { invalidateGameThemeCache, refreshGameFacts } from './home.js';
import { t } from './i18n.js';
import { prefs } from './prefs.js';
import { isEmulated, isFavorite } from './games.js';
import { gfnCopy } from './gfn.js';
import { playOnGfn } from './launch.js';
import {
  applyLibrarySettingsUpdate,
  hideGameFromVesper,
  openLibraryModal,
  openRemoveManualConfirm,
  setGameFavorite
} from './library.js';
import { playedSeconds, saveTypedPlayTime, typedPlayTime } from './play-time.js';
import { achievementsOfGame, openAchievements } from './profile.js';
import { changeFinishDay } from './profile-home.js';
import { changeSetting, closeSettings, openSettings, renderSettings } from './settings.js';
import { state } from './state.js';
import { askUninstall, canUninstall } from './uninstall.js';
import type { Game, SettingsCategory, SettingsOption, SettingsRow, ArtworkKind, ArtworkSpec, SettingValue } from './types.js';
import type { GameTvOverride } from './backend-types.js';
import type { DurationKind } from './durations.js';

export const HDR_OPTIONS = [
  { value: 'on', get label() { return t('gameopt.hdr.on'); } },
  { value: 'off', get label() { return t('gameopt.hdr.off'); } },
  { value: 'keep', get label() { return t('settings.keep_unchanged'); } }
];

export const ARTWORK_KINDS: Record<ArtworkKind, ArtworkSpec> = {
  poster: { list: 'grids', currentKey: 'current_poster', cols: 3, max: 24 },
  hero: { list: 'heroes', currentKey: 'current_hero', cols: 1, max: 12 },
  logo: { list: 'logos', currentKey: 'current_logo', cols: 2, max: 16 },
  square: { list: 'squares', currentKey: 'current_square', cols: 3, max: 24 },
  avatar: { cols: 4 }
};

export const EMPTY_OVERRIDE = {
  resolution: null,
  refresh_hz: null,
  hdr_mode: null,
  audio_device_id: null,
  vrr_fullscreen_hint: null
};

// Ce que chacun note de sa partie : la Fiche le montre, c'est ici que ça se change
function playthroughRows(game: Game): SettingsRow[] {
  const { note, times: own = {}, status, completed_at: finishedAt } = getGameMeta(game.id);
  const times = durationsOf(game) || ({} as Partial<Record<DurationKind, number>>);
  const redraw = () => state.settings.mode && renderSettings();
  return [
    {
      id: 'status',
      label: t('hub.status'),
      value: getGameStatus(game.id).id,
      options: GAME_STATUSES.map((s) => ({ value: s.id, label: s.label })),
      choose: (id: string) => {
        setGameStatus(game.id, id);
        redraw();
      }
    },
    ...(isFinished(status)
      ? [
          {
            id: 'finish-day',
            label: t('profile.finish_day'),
            text: finishedAt ? formatUnlockDate(finishedAt) : t('settings.unset'),
            run: () => changeFinishDay(game.title, [game.id], finishedAt || 0)
          }
        ]
      : []),
    // Aucune boutique ne compte le temps de ceux-là : ce qui a été joué avant Vesper s'écrit ici
    ...(game.store_id === 'manual' || isEmulated(game)
      ? [
          {
            id: 'playtime',
            label: t('hub.playtime'),
            hint: t('gameopt.playtime_hint'),
            text: playedSeconds(game.id) >= 60 ? formatPlayed(playedSeconds(game.id)) : t('hub.dur_define'),
            input: {
              current: typedPlayTime(game.id),
              maxLength: 10,
              note: t('gameopt.playtime_note'),
              save: (text: string) => saveTypedPlayTime(game, text)
            }
          }
        ]
      : []),
    {
      id: 'note',
      label: t('hub.note'),
      hint: note || t('hub.note_empty'),
      input: { current: note || '', maxLength: 240, note: t('hub.note_placeholder'), save: (text: string) => saveGameNote(game.id, text) }
    },
    {
      id: 'rating',
      label: t('hub.rating'),
      value: getGameRating(game.id),
      options: [5, 4, 3, 2, 1, 0].map((n) => ({ value: n, label: n ? '★'.repeat(n) : t('hub.rating_none') })),
      choose: (value) => {
        setGameRating(game.id, value);
        sayDone(value ? t('hub.rating_saved', { rating: value }) : t('hub.rating_none'));
        refreshGameFacts();
        redraw();
      }
    },
    ...DURATION_KINDS.map(({ id, label, hint }) => ({
      id: `duration-${id}`,
      label: `${t('hub.duration')} · ${label}`,
      hint,
      text: times[id] ? formatPlayed(times[id]) : t('hub.dur_define'),
      input: {
        current: own[id] ? formatPlayed(own[id]) : '',
        maxLength: 10,
        note: t('hub.dur_edit_placeholder'),
        save: (text: string) => saveOwnTime(game, id, text)
      }
    })),
    {
      label: 'HowLongToBeat',
      hint: t('gameopt.hltb_hint'),
      run: () => invokeBackend('open_howlongtobeat', { gameId: game.id, title: game.title })
    },
    ...(igdbReady() ? [] : [{ label: t('hub.dur_fill_igdb'), hint: t('dur.igdb_client_id_hint'), run: () => openSettings('global', 'igdb') }])
  ];
}

export function getGameSettings(game: Game): SettingsCategory[] {
  const gp = state.globalProfile;
  const ov = state.gameOverrides[game.id] || {};
  const progress = achievementsOfGame(game.id);
  const setting = (key: keyof GameTvOverride, label: string, options: SettingsOption[], byDefault: string) => ({
    label,
    value: ov[key] == null ? null : ov[key],
    options: [{ value: null, label: t('gameopt.as_in_settings'), sub: byDefault }, ...options],
    set: (value: SettingValue) => {
      state.gameOverrides[game.id] = { ...EMPTY_OVERRIDE, ...ov, [key]: value };
    }
  });

  const display: SettingsRow[] = [
    setting('resolution', t('settings.resolution'), resolutionOptions(ov.resolution || undefined), formatRes(gp.resolution)),
    setting(
      'refresh_hz',
      t('settings.refresh_hz'),
      availableRefreshRates(ov.refresh_hz || undefined)
        .filter((hz) => hz > 0)
        .map((hz) => ({ value: hz, label: `${hz} Hz` })),
      gp.refresh_hz ? `${gp.refresh_hz} Hz` : t('settings.refresh_tv_default')
    ),
    setting('hdr_mode', t('settings.hdr'), HDR_OPTIONS, (HDR_OPTIONS.find((o) => o.value === gp.hdr_mode) || HDR_OPTIONS[2]).label),
    setting('audio_device_id', t('settings.audio_output'), audioOptions(), findAudioName(gp.audio_device_id))
  ];
  if (effectivePresetForGame(game.id).hasCustom) {
    display.push({
      label: t('gameopt.reset_overrides'),
      run: () =>
        changeSetting(() => {
          delete state.gameOverrides[game.id];
        })
    });
  }

  const square = prefs.shape === 'square';
  const posterHint = t(!game.cover_data_url ? 'gameopt.poster_none' : game.cover_missing ? 'gameopt.poster_icon' : 'gameopt.poster_current');
  const images: SettingsRow[] = gp.steamgriddb_api_key
    ? [
        {
          label: t('gameopt.change_poster'),
          hint: posterHint,
          poster: game.cover_data_url || '',
          artwork: 'poster'
        },
        ...(square
          ? [
              {
                label: t('gameopt.change_square'),
                hint: t(game.square_data_url ? 'gameopt.poster_current' : 'gameopt.square_none'),
                cover: game.square_data_url || '',
                artwork: 'square' as const
              }
            ]
          : []),
        {
          label: t('gameopt.change_hero'),
          hint: game.hero_data_url ? t('gameopt.hero_current') : t('gameopt.hero_none'),
          wide: game.hero_data_url || '',
          artwork: 'hero'
        },
        {
          label: t('gameopt.change_logo'),
          hint: game.logo_data_url ? t('gameopt.logo_current') : t('gameopt.logo_none'),
          wide: game.logo_data_url || '',
          artwork: 'logo'
        }
      ]
    : [
        {
          label: t('gameopt.choose_other_images'),
          hint: t('gameopt.needs_sgdb_key'),
          poster: game.cover_data_url || '',
          run: () => openSettings('global', 'sgdb')
        }
      ];
  images.push(
    {
      id: 'import-poster',
      label: t('gameopt.import_poster'),
      hint: t('gameopt.import_poster_hint'),
      poster: game.cover_data_url || '',
      run: () => pickLocalArtwork(game, 'poster')
    },
    ...(square
      ? [
          {
            label: t('gameopt.import_square'),
            hint: t('gameopt.import_poster_hint'),
            cover: game.square_data_url || '',
            run: () => pickLocalArtwork(game, 'square')
          }
        ]
      : []),
    {
      label: t('gameopt.import_hero'),
      hint: t('gameopt.import_hero_hint'),
      wide: game.hero_data_url || '',
      run: () => pickLocalArtwork(game, 'hero')
    },
    {
      label: t('gameopt.import_logo'),
      hint: t('gameopt.import_logo_hint'),
      wide: game.logo_data_url || '',
      run: () => pickLocalArtwork(game, 'logo')
    },
    {
      label: t('gameopt.import_theme_audio'),
      hint: t('gameopt.import_theme_audio_hint'),
      run: () => pickGameThemeAudio(game)
    },
    {
      label: t('gameopt.reset_artwork'),
      hint: t('gameopt.reset_artwork_hint'),
      run: () => resetArtwork(game)
    }
  );

  const online = gfnCopy(game);
  const library: SettingsRow[] = [
    ...(online
      ? [
          {
            id: 'gfn',
            label: t('gfn.play'),
            hint: t('gfn.play_hint'),
            run: () => {
              closeSettings();
              return playOnGfn(online);
            }
          }
        ]
      : []),
    {
      label: t('gameopt.open_hub'),
      hint: t('gameopt.open_hub_hint'),
      run: () => {
        closeSettings();
        openGameHub(game.id);
      }
    },
    {
      label: t('hero.favorite'),
      toggle: true,
      value: isFavorite(game.id),
      run: () => setGameFavorite(game, !isFavorite(game.id))
    }
  ];
  if (isEmulated(game)) {
    const { settings: emu, found } = state.emulation;
    const system = game.store_id.slice(4);
    const options = found.emulators
      .filter((e) => e.systems.includes(system))
      .map((e) => ({ value: e.path, label: e.name, sub: e.path }));
    const perGame = (emu.per_game || {})[game.id] || '';
    const usual =
      (!perGame && game.launch_target && game.launch_target.kind === 'executable' && game.launch_target.path) ||
      emu.emulators[system] ||
      '';
    const usualName = (options.find((o) => o.value === usual) || { label: usual.split('\\').pop() }).label;
    library.push({
      label: t('gameopt.emulator'),
      value: perGame,
      options: [{ value: '', label: t('gameopt.as_in_settings'), sub: usualName }, ...options],
      choose: (path: string) =>
        saveEmulation((s) => {
          s.per_game = s.per_game || {};
          if (path) s.per_game[game.id] = path;
          else delete s.per_game[game.id];
        })
    });
  }
  if (game.store_id !== 'manual') {
    library.push({
      label: t('gameopt.display_name'),
      hint: t('gameopt.display_name_hint'),
      text: game.title,
      input: {
        current: game.title,
        maxLength: 100,
        note: t('gameopt.display_name_note'),
        save: async (title: string) => {
          if (title === game.title) return;
          applyLibrarySettingsUpdate(await invokeBackend('set_game_title', { gameId: game.id, title }));
          showToast(title ? t('gameopt.display_name_saved') : t('gameopt.display_name_reset'), false, { kind: 'success' });
        }
      }
    });
  } else {
    library.push({
      label: t('gameopt.edit_game'),
      hint: t('gameopt.edit_game_hint'),
      run: () => {
        closeSettings();
        openLibraryModal('form', game.id);
      }
    });
  }
  library.push(...getAdminRows(game));
  library.push({
    label: t('gameopt.hide_game'),
    hint: t('gameopt.hide_game_hint'),
    run: () => hideGameFromVesper(game)
  });
  if (canUninstall(game)) {
    library.push({
      id: 'uninstall',
      label: t('storage.uninstall'),
      hint: t(game.store_id === 'xbox' ? 'gameopt.uninstall_direct_hint' : 'gameopt.uninstall_hint'),
      danger: true,
      run: () => askUninstall(game)
    });
  }
  if (game.store_id === 'manual') {
    library.push({
      label: t('gameopt.remove_from_vesper'),
      hint: t('gameopt.remove_from_vesper_hint'),
      danger: true,
      run: () => openRemoveManualConfirm(game)
    });
  }

  const launchRows = getLaunchRows(game);

  // Ce qu'on vient faire d'abord ; ce qui se remplit vient après
  return [
    { icon: 'games', label: t('settings.cat.library'), rows: library },
    ...(gp.desktop_only || gp.handheld_mode
      ? []
      : [
          {
            icon: 'tv',
            label: t('gameopt.cat.av'),
            note: t('gameopt.cat.av_note'),
            rows: display
          }
        ]),
    { icon: 'image', label: t('gameopt.cat.images'), rows: images },
    { icon: 'collections', ...getGameCollectionSettings(game, () => state.settings.mode && renderSettings()) },
    { icon: 'flag', label: t('hub.your_game'), rows: playthroughRows(game) },
    ...(launchRows.length ? [{ icon: 'advanced', label: t('gameopt.cat.launch'), rows: launchRows }] : []),
    ...(progress
      ? [{ icon: 'achievements', label: t('hub.achievements'), rows: [{ label: t('gameopt.view_achievements'), progress, run: () => openAchievements(progress) }] }]
      : [])
  ];
}

async function pickLocalArtwork(game: Game, kind: string) {
  try {
    const ev = await invokeBackend('pick_local_artwork', { gameId: game.id, kind });
    if (ev) {
      if (ev.cover_data_url) Object.assign(game, { cover_data_url: ev.cover_data_url, cover_missing: false });
      if (ev.hero_data_url) game.hero_data_url = ev.hero_data_url;
      if (ev.logo_data_url) game.logo_data_url = ev.logo_data_url;
      if (ev.square_data_url) game.square_data_url = ev.square_data_url;
      showToast(t('gameopt.local_art_applied', { title: game.title }), false, { kind: 'success' });
      if (state.settings.mode) renderSettings();
    }
  } catch (err) {
    showToast(String(err), true);
  }
}

async function pickGameThemeAudio(game: Game) {
  try {
    const url = await invokeBackend('pick_game_theme_audio', { gameId: game.id });
    if (url) {
      invalidateGameThemeCache(game.id);
      showToast(t('gameopt.theme_audio_applied', { title: game.title }), false, { kind: 'audio' });
    }
  } catch (err) {
    showToast(String(err), true);
  }
}

async function resetArtwork(game: Game) {
  try {
    await invokeBackend('reset_game_artwork', { gameId: game.id });
    showToast(t('gameopt.reset_art_toast', { title: game.title }), false, { kind: 'success' });
  } catch (err) {
    showToast(String(err), true);
  }
}
