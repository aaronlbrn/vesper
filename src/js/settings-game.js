/* Options d’un jeu */
import { invokeBackend } from './backend.js';
import {
  audioOptions,
  availableRefreshRates,
  effectivePresetForGame,
  findAudioName,
  resolutionOptions
} from './displays.js';
import { saveEmulation } from './emulation.js';
import { getGameCollectionSettings } from './collections.js';
import { showToast } from './feedback.js';
import { formatRes } from './format.js';
import { openGameHub } from './game-hub.js';
import { invalidateGameThemeCache } from './home.js';
import { isEmulated, isFavorite } from './games.js';
import {
  applyLibrarySettingsUpdate,
  hideGameFromVesper,
  openLibraryModal,
  openRemoveManualConfirm,
  setGameFavorite
} from './library.js';
import { achievementsOfGame, openAchievements } from './profile.js';
import { changeSetting, closeSettings, openSettings, renderSettings } from './settings.js';
import { state } from './state.js';

export const HDR_OPTIONS = [
  { value: 'on', label: 'Activé' },
  { value: 'off', label: 'Désactivé' },
  { value: 'keep', label: 'Ne pas modifier' }
];

export const ARTWORK_KINDS = {
  poster: { list: 'grids', currentKey: 'current_poster', cols: 3, max: 24 },
  hero: { list: 'heroes', currentKey: 'current_hero', cols: 1, max: 12 },
  logo: { list: 'logos', currentKey: 'current_logo', cols: 2, max: 16 },
  avatar: { cols: 4 }
};

export const EMPTY_OVERRIDE = {
  resolution: null,
  refresh_hz: null,
  hdr_mode: null,
  audio_device_id: null,
  vrr_fullscreen_hint: null
};

export function getGameSettings(game) {
  const gp = state.globalProfile;
  const ov = state.gameOverrides[game.id] || {};
  const progress = achievementsOfGame(game.id);
  const setting = (key, label, options, byDefault) => ({
    label,
    value: ov[key] == null ? null : ov[key],
    options: [{ value: null, label: 'Comme dans Réglages', sub: byDefault }, ...options],
    set: (value) => {
      state.gameOverrides[game.id] = { ...EMPTY_OVERRIDE, ...ov, [key]: value };
    }
  });

  const display = [
    setting('resolution', 'Résolution', resolutionOptions(), formatRes(gp.resolution)),
    setting(
      'refresh_hz',
      'Fréquence',
      availableRefreshRates()
        .filter((hz) => hz > 0)
        .map((hz) => ({ value: hz, label: `${hz} Hz` })),
      gp.refresh_hz ? `${gp.refresh_hz} Hz` : 'Celle de la télé'
    ),
    setting('hdr_mode', 'HDR', HDR_OPTIONS, (HDR_OPTIONS.find((o) => o.value === gp.hdr_mode) || HDR_OPTIONS[2]).label),
    setting('audio_device_id', 'Sortie du son', audioOptions(), findAudioName(gp.audio_device_id))
  ];
  if (effectivePresetForGame(game.id).hasCustom) {
    display.push({
      label: 'Tout remettre comme dans Réglages',
      run: () =>
        changeSetting(() => {
          delete state.gameOverrides[game.id];
        })
    });
  }

  const images = gp.steamgriddb_api_key
    ? [
        {
          label: 'Changer la jaquette',
          hint: game.cover_data_url ? 'Image actuelle affichée à droite' : 'Aucune jaquette',
          poster: game.cover_data_url || '',
          currentSrc: game.cover_data_url || '',
          artwork: 'poster'
        },
        {
          label: 'Changer le fond d’écran',
          hint: game.hero_data_url ? 'Fond actuel affiché à droite' : 'Aucun fond d’écran',
          wide: game.hero_data_url || '',
          currentSrc: game.hero_data_url || '',
          artwork: 'hero'
        },
        {
          label: 'Changer le titre dessiné',
          hint: game.logo_data_url ? 'Titre actuel affiché à droite' : 'Aucun titre dessiné',
          wide: game.logo_data_url || '',
          currentSrc: game.logo_data_url || '',
          artwork: 'logo'
        }
      ]
    : [
        {
          label: 'Choisir d’autres images',
          hint: 'Demande une clé SteamGridDB gratuite',
          poster: game.cover_data_url || '',
          run: () => openSettings('global', 'sgdb')
        }
      ];
  images.push(
    {
      label: 'Importer une jaquette locale',
      hint: 'PNG, JPG ou WebP depuis ce PC (sans clé SteamGridDB)',
      poster: game.cover_data_url || '',
      run: () => pickLocalArtwork(game, 'poster')
    },
    {
      label: 'Importer un fond d’écran local',
      hint: 'PNG, JPG ou WebP depuis ce PC',
      wide: game.hero_data_url || '',
      run: () => pickLocalArtwork(game, 'hero')
    },
    {
      label: 'Importer un logo local',
      hint: 'PNG ou WebP transparent recommandé',
      wide: game.logo_data_url || '',
      run: () => pickLocalArtwork(game, 'logo')
    },
    {
      label: 'Importer un thème musical local',
      hint: 'MP3, OGG ou WAV joué doucement à la sélection sur l’accueil',
      run: () => pickGameThemeAudio(game)
    },
    {
      label: 'Revenir aux images automatiques',
      hint: 'Images officielles, mises à jour avec les événements du jeu',
      run: () => resetArtwork(game)
    }
  );

  const library = [
    {
      label: 'Ouvrir la fiche complète',
      hint: 'Clips du jeu, sessions, succès et note personnelle',
      run: () => {
        closeSettings();
        openGameHub(game.id);
      }
    },
    {
      label: 'Favori',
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
      label: 'Émulateur',
      value: perGame,
      options: [{ value: '', label: 'Comme dans Réglages', sub: usualName }, ...options],
      choose: (path) =>
        saveEmulation((s) => {
          s.per_game = s.per_game || {};
          if (path) s.per_game[game.id] = path;
          else delete s.per_game[game.id];
        })
    });
  }
  if (game.store_id !== 'manual') {
    library.push({
      label: 'Nom affiché',
      hint: 'Sert aussi à chercher les images',
      text: game.title,
      input: {
        current: game.title,
        maxLength: 100,
        note: 'Laissez vide pour revenir au nom d’origine. Les fichiers du jeu ne changent pas.',
        save: async (title) => {
          if (title === game.title) return;
          applyLibrarySettingsUpdate(await invokeBackend('set_game_title', { gameId: game.id, title }));
          showToast(title ? 'Nom enregistré. Recherche des images…' : 'Nom d’origine rétabli.');
        }
      }
    });
  } else {
    library.push({
      label: 'Modifier ce jeu',
      hint: 'Nom, emplacement, arguments ou jaquette',
      run: () => {
        closeSettings();
        openLibraryModal('form', game.id);
      }
    });
  }
  library.push({
    label: 'Masquer ce jeu',
    hint: 'Il se retrouve dans Réglages, Bibliothèque, Jeux masqués',
    run: () => hideGameFromVesper(game)
  });
  if (game.store_id === 'manual') {
    library.push({
      label: 'Retirer de Vesper',
      hint: 'Aucun fichier n’est supprimé du disque',
      danger: true,
      run: () => openRemoveManualConfirm(game)
    });
  }

  return [
    ...(gp.desktop_only || gp.handheld_mode
      ? []
      : [
          {
            label: 'Image et son',
            note: 'Appliqué à Windows avant le lancement de ce jeu. Les réglages du jeu ne changent pas.',
            rows: display
          }
        ]),
    { label: 'Images du jeu', rows: images },
    { label: 'Bibliothèque', rows: library },
    getGameCollectionSettings(game, () => state.settings.mode && renderSettings()),
    ...(progress
      ? [{ label: 'Succès', rows: [{ label: 'Voir les succès', progress, run: () => openAchievements(progress) }] }]
      : [])
  ];
}

async function pickLocalArtwork(game, kind) {
  try {
    const ev = await invokeBackend('pick_local_artwork', { gameId: game.id, kind });
    if (ev) {
      if (ev.cover_data_url) game.cover_data_url = ev.cover_data_url;
      if (ev.hero_data_url) game.hero_data_url = ev.hero_data_url;
      if (ev.logo_data_url) game.logo_data_url = ev.logo_data_url;
      showToast(`Image locale appliquée à ${game.title}.`);
      if (state.settings.mode) renderSettings();
    }
  } catch (err) {
    showToast(String(err), true);
  }
}

async function pickGameThemeAudio(game) {
  try {
    const url = await invokeBackend('pick_game_theme_audio', { gameId: game.id });
    if (url) {
      invalidateGameThemeCache(game.id);
      showToast(`Thème musical appliqué à ${game.title}.`);
    }
  } catch (err) {
    showToast(String(err), true);
  }
}

async function resetArtwork(game) {
  try {
    await invokeBackend('reset_game_artwork', { gameId: game.id });
    showToast(`Recherche des images officielles de ${game.title}…`);
  } catch (err) {
    showToast(String(err), true);
  }
}
