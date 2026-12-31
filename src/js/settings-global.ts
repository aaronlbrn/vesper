/* Réglages de Vesper */
import { getLayoutRows } from './arrange.js';
import { appUpdateSettingsRow } from './app-update.js';
import { getCollectionRows } from './collections.js';
import { checkPadConflicts, padFamily, padLabels } from './controller-help.js';
import { getIgdbRows, igdbReady } from './durations.js';
import { invokeBackend } from './backend.js';
import { FIRST_GESTURES, captureWords, chosenGestures, gestureText } from './clip-gesture.js';
import type { CaptureKind } from './clip-gesture.js';
import { openClips } from './clips.js';
import { BUTTON_STYLE_LABELS, BUTTON_STYLE_MODES, DPI_OPTIONS } from './constants.js';
import {
  audioOptions,
  availableRefreshRates,
  displayOptions,
  findDisplay,
  resolutionOptions,
  streamDisplayOptions,
  streamRefreshRates,
  streamResolutionOptions
} from './displays.js';
import { getEmulationRows } from './emulation.js';
import { showToast } from './feedback.js';
import { capitalize } from './format.js';
import { getHiddenGames } from './games.js';
import { openGesture } from './gesture-recorder.js';
import { t, tCount } from './i18n.js';
import { applyHandheldMode, refreshBrightness, refreshSystemBattery, usageMode } from './handheld.js';
import { renderStage } from './home.js';
import { openAddGame, openLibraryModal, rescanAllStores } from './library.js';
import { loadPassGames, PASS_NAMES } from './game-pass.js';
import { loadFreeGames } from './free-games.js';
import { loadGfnGames } from './gfn.js';
import { loadLunaGames } from './luna.js';
import { loadCloudGames, planHasCloud } from './xcloud.js';
import { forgetMoments } from './moments.js';
import { getSpotifyPage, loadMusicAccount, spotifyText } from './music.js';
import { openPadTest } from './pad-test.js';
import { getPowerOnRows, loadSignIn } from './power-on.js';
import { getAchievementServicePages, getAchievementServiceRows } from './profile.js';
import { closeSettings, openSettingsPage, renderSettings } from './settings.js';
import { HDR_OPTIONS } from './settings-game.js';
import { openSetupWizard } from './setup.js';
import { state } from './state.js';
import { brandRow, densityRow, getBootRows, getHomeLookRows, getSoundRows, getThemeRows, languageRow, prefRow } from './theme.js';
import { getProRows, isPro, proTag, requirePro } from './pro.js';
import { askReport } from './report.js';
import { startTour } from './tour.js';
import { askExport, askImport } from './transfer.js';
import { nudgeTvMargin, tvMarginHtml, tvMarginText } from './tv-margin.js';
import { activateStreamModeHardware, toggleFullscreenWindow } from './tv.js';
import type { GlobalProfile, SettingsCategory, SettingsRow, SettingValue } from './types.js';
import type { StreamProfile } from './backend-types.js';

const afterCloseOptions = () => [
  { value: 'vesper_tv', label: t('settings.after_close.tv') },
  { value: 'restore_desktop', label: t('header.switch_desk') }
];

const desktopLaunchOptions = () => [
  { value: 'ask', label: t('settings.desktop_launch.ask') },
  { value: 'tv', label: t('settings.desktop_launch.tv') },
  { value: 'desktop', label: t('settings.desktop_launch.desktop') }
];

const deskScreensOptions = () => [
  { value: 'tv_only', label: t('settings.desk_screens.off'), sub: t('settings.desk_screens.off_sub') },
  { value: 'tv_primary', label: t('settings.desk_screens.on'), sub: t('settings.desk_screens.on_sub') },
  { value: 'extend', label: t('settings.desk_screens.keep'), sub: t('settings.desk_screens.keep_sub') }
];

const setting = (key: keyof GlobalProfile, rest: SettingsRow): SettingsRow => ({
  id: key,
  value: state.globalProfile[key],
  set: (value: SettingValue) => {
    state.globalProfile[key] = value as never;
  },
  ...rest
});

/** Une ligne qui ouvre sa propre page. Retour ramène ici */
const pageRow = (id: string, hint: string): SettingsRow => ({ id: `page-${id}`, label: t(`settings.cat.${id}`), hint: hint.replace(/[.。]$/, ''), page: true, run: () => openSettingsPage(id) });

/** Un réglage qui fait quitter les Réglages */
const leaving = (run: () => unknown) => () => {
  closeSettings();
  run();
};

function usageRow(): SettingsRow {
  const gp = state.globalProfile;
  return {
    id: 'usage_mode',
    label: t('settings.usage_mode'),
    hint: t('settings.usage_mode_hint'),
    value: usageMode(),
    options: [
      { value: 'tv', label: t('settings.usage.tv'), sub: t('settings.usage.tv_sub') },
      { value: 'handheld', label: t('settings.usage.handheld'), sub: t('settings.usage.handheld_sub') },
      { value: 'desktop', label: t('settings.usage.desktop'), sub: t('settings.usage.desktop_sub') }
    ],
    set: (mode: string) => {
      gp.handheld_mode = mode === 'handheld';
      gp.desktop_only = mode === 'desktop';
      if (mode !== 'tv') gp.desktop_launch_mode = 'desktop';
      applyHandheldMode();
      if (gp.handheld_mode) {
        refreshSystemBattery();
        refreshBrightness();
      }
      renderStage();
    }
  };
}

function screenRows(): SettingsRow[] {
  const gp = state.globalProfile;
  const display = findDisplay(gp.target_display);
  return [
    pageRow('picture', t('settings.picture_hint')),
    setting('after_game_close', { label: t('settings.after_close'), options: afterCloseOptions() }),
    setting('desktop_launch_mode', {
      id: 'desktop_launch',
      label: t('settings.desktop_launch'),
      value: gp.desktop_launch_mode || 'ask',
      options: desktopLaunchOptions()
    }),
    {
      id: 'display',
      label: t('settings.tv_display'),
      value: display && display.id,
      options: displayOptions(),
      set: (id: string) => {
        const d = state.hardware.displays.find((x) => x.id === id);
        if (!d) return; // télé débranchée : garder son nom
        gp.target_display = id;
        gp.target_display_name = d.name;
      }
    },
    setting('multi_monitor_mode', { label: t('settings.desk_screens'), options: deskScreensOptions() }),
    setting('tv_on_pad', { id: 'tv_on_pad', label: t('settings.tv_on_pad'), hint: t('settings.tv_on_pad_hint'), toggle: true }),
    setting('quiet_windows', { id: 'quiet_windows', label: t('settings.quiet_windows'), hint: t('settings.quiet_windows_hint'), toggle: true }),
    {
      id: 'tv_margin',
      label: t('settings.tv_margin'),
      hint: t('settings.tv_margin_hint'),
      text: tvMarginText(),
      level: { html: tvMarginHtml, nudge: nudgeTvMargin, save: true }
    }
  ];
}

function imageRows(): SettingsRow[] {
  return [
    setting('resolution', { id: 'resolution', label: t('settings.resolution'), options: resolutionOptions() }),
    setting('refresh_hz', {
      label: t('settings.refresh_hz'),
      options: availableRefreshRates().map((hz) => ({ value: hz, label: hz ? `${hz} Hz` : t('settings.refresh_tv_default') }))
    }),
    setting('hdr_mode', { label: t('settings.hdr'), options: HDR_OPTIONS }),
    setting('dpi_scale', {
      label: t('settings.dpi_scale'),
      options: DPI_OPTIONS.map((v) => ({ value: v, label: v ? `${v}\u00a0%` : t('settings.keep_unchanged') }))
    })
  ];
}

function padRows(): SettingsRow[] {
  const conflicts = state.padConflicts || [];
  const pad = padLabels(true);
  return [
    setting('menu_vibrations', { label: t('settings.menu_vibrations'), hint: t('settings.menu_vibrations_hint'), toggle: true }),
    setting('guide_wake_enabled', {
      label: t('settings.guide_wake'),
      hint: t('settings.guide_wake_hint', { guide: pad.guide.replace(/^./, (c) => c.toUpperCase()), tvCombo: pad.tvCombo }),
      toggle: true
    }),
    ...(state.detectedPadBrand === 'playstation'
      ? [
          setting('guide_hold_switcher', {
            id: 'guide_hold_switcher',
            label: t('settings.guide_hold'),
            hint: t('settings.guide_hold_hint'),
            toggle: true
          })
        ]
      : []),
    setting('dualsense_effects', { label: t('settings.dualsense'), hint: t('settings.dualsense_hint'), toggle: true }),
    setting('button_style', {
      id: 'buttons',
      label: t('settings.buttons'),
      options: BUTTON_STYLE_MODES.map((v) => ({ value: v, label: BUTTON_STYLE_LABELS[v] }))
    }),
    { id: 'pad_test', label: t('padtest.row'), hint: t('padtest.row_hint'), run: openPadTest },
    setting('global_hotkeys_enabled', {
      id: 'hotkeys',
      label: t('settings.hotkeys'),
      hint:
        state.globalProfile.global_hotkeys_enabled && state.hotkeyWarning
          ? state.hotkeyWarning
          : t('settings.hotkeys_hint', captureWords(state.globalProfile, padFamily())),
      toggle: true
    }),
    {
      id: 'pad_conflicts',
      label: t('settings.pad_conflicts'),
      text: conflicts.length ? conflicts.map((c) => c.app_name).join(', ') : t('settings.pad_conflicts_none'),
      hint: conflicts.length
        ? conflicts[0].advice
        : t('settings.pad_conflicts_hint', { combo: `${pad.lb} + ${pad.rb} + ${pad.menu}` }),
      run: async () => {
        const [found] = await checkPadConflicts(false);
        if (!found) {
          showToast(t('settings.pad_conflicts_none_toast'), false, { kind: 'pad' });
          return;
        }
        showToast(t('settings.pad_conflicts_found_toast', { app: found.app_name, advice: found.advice }), false, {
          kind: 'pad',
          title: t('settings.pad_conflicts_found_title', { app: found.app_name }),
          body: found.advice
        });
      }
    }
  ];
}

/* Chaque choix se voit tout de suite : sur la page entière, et sur l'exemple au-dessus des lignes */
function accessibilityRows(): SettingsRow[] {
  const pad = padLabels(true, false);
  const messages = setting('message_scale', {
    label: t('a11y.messages'),
    options: [100, 150, 200].map((value) => ({ value, label: t(`a11y.messages_${value}`) }))
  });
  return [
    densityRow(),
    prefRow('contrast', { label: t('a11y.contrast'), hint: t('a11y.contrast_hint'), toggle: true }),
    prefRow('motion', {
      label: t('a11y.motion'),
      options: ['auto', 'reduced', 'full'].map((value) => ({ value, label: t(`a11y.motion_${value}`) }))
    }),
    {
      ...messages,
      set: (value: SettingValue) => {
        messages.set!(value);
        showToast(t('a11y.messages_example'));
      }
    },
    prefRow('swap_confirm', {
      label: t('a11y.swap', { confirm: pad.confirm, cancel: pad.cancel }),
      hint: t('a11y.swap_hint'),
      toggle: true
    })
  ];
}

/** L'abonnement est lu dans l'application Xbox : sans lui, il n'y a rien à montrer */
function gamePassRow(): SettingsRow {
  const id = 'game_pass';
  const label = 'Game Pass';
  if (!state.passPlan) {
    return {
      id,
      label,
      text: t('settings.game_pass_missing'),
      hint: t('settings.game_pass_missing_hint'),
      run: async () => {
        await loadPassGames(true);
        const plan = PASS_NAMES[state.passPlan!];
        showToast(plan ? t('settings.game_pass_found', { plan }) : t('settings.game_pass_missing_hint'), false, {
          kind: plan ? 'success' : 'info'
        });
      }
    };
  }
  const row = setting('show_game_pass', {
    id,
    label,
    hint: t('settings.game_pass_hint', { plan: PASS_NAMES[state.passPlan] }),
    toggle: true
  });
  return {
    ...row,
    set: (on: boolean) => {
      row.set!(on);
      loadPassGames(true);
    }
  };
}

/** Rien sur le PC ne dit qui est abonné : à chacun de le demander */
function lunaRow(): SettingsRow {
  const row = setting('show_luna', { id: 'luna', label: 'Amazon Luna', hint: t('settings.luna_hint'), toggle: true });
  return {
    ...row,
    set: (on: boolean) => {
      row.set!(on);
      loadLunaGames(true);
    }
  };
}

/** Seulement avec l'application de NVIDIA */
function gfnRow(): SettingsRow[] {
  if (!state.gfnInstalled) return [];
  const row = setting('show_gfn', { id: 'gfn', label: 'GeForce NOW', hint: t('settings.gfn_hint'), toggle: true });
  return [
    {
      ...row,
      set: (on: boolean) => {
        row.set!(on);
        loadGfnGames(true);
      }
    }
  ];
}

/** Seulement avec une formule qui le permet */
function cloudRow(): SettingsRow[] {
  if (!planHasCloud()) return [];
  const hint = t('settings.xcloud_hint', { plan: PASS_NAMES[state.passPlan!] });
  const row = setting('show_xcloud', { id: 'xcloud', label: 'Xbox Cloud Gaming', hint, toggle: true });
  return [
    {
      ...row,
      set: (on: boolean) => {
        row.set!(on);
        loadCloudGames(true);
      }
    }
  ];
}

/** Masqués, plus rien n'est demandé aux boutiques */
function freeGamesRow(): SettingsRow {
  const row = setting('show_free_games', { id: 'free_games', label: t('settings.free_games'), hint: t('settings.free_games_hint'), toggle: true });
  return {
    ...row,
    set: (on: boolean) => {
      row.set!(on);
      loadFreeGames(true);
    }
  };
}

/** Éteinte, son onglet s'en va et plus rien n'est demandé aux boutiques */
const dealsRow = () => setting('show_deals', { id: 'deals', label: t('nav.deals'), hint: t('settings.deals_hint'), toggle: true });

/** Ce que les amis voient. Pendant un jeu PC, Vesper se retire : Discord, ou le jeu, le montre mieux */
function discordRow(): SettingsRow {
  const row = setting('discord_rpc_enabled', { id: 'discord_status', label: t('settings.discord_rpc'), hint: t('settings.discord_rpc_hint'), toggle: true });
  return {
    ...row,
    set: (on: boolean) => {
      row.set!(on);
      // L'ancien choix « Seulement les jeux » tient jusqu'à ce qu'on rallume
      if (on) state.globalProfile.discord_in_menus = true;
    }
  };
}

function gamesRows(): SettingsRow[] {
  const found = state.watchedCandidates.count;
  const hidden = getHiddenGames().length;
  const moments = setting('moments_enabled', { label: t('settings.moments'), hint: t('settings.moments_hint'), toggle: true });
  return [
    {
      id: 'lib_add',
      label: t('settings.lib.add'),
      hint: found
        ? tCount(found, 'settings.lib.add_found_one', 'settings.lib.add_found_many')
        : t('settings.lib.add_hint'),
      run: leaving(openAddGame)
    },
    pageRow('storage', t('settings.storage_hint')),
    pageRow('clips', t('settings.clips_hint')),
    pageRow('collections', t('settings.collections_note')),
    pageRow('online', t('settings.online_hint')),
    { id: 'lib_rescan', label: t('settings.lib.rescan'), run: leaving(rescanAllStores) },
    pageRow('emulation', t('settings.emulation_note')),
    {
      id: 'lib_hidden',
      label: t('settings.lib.hidden'),
      text: hidden ? String(hidden) : t('settings.none'),
      run: leaving(() => openLibraryModal('hidden', null))
    },
    {
      ...moments,
      set: (on: boolean) => {
        moments.set!(on);
        if (!on) forgetMoments();
      }
    },
    {
      ...pageRow('stream', t('settings.stream_hint')),
      label: proTag(t('settings.cat.stream')),
      run: () => {
        if (requirePro()) openSettingsPage('stream');
      }
    }
  ];
}

/** Ce que Vesper va chercher en ligne : les offres des boutiques, ce qu'elles donnent, et les abonnements */
const onlineRows = (): SettingsRow[] => [dealsRow(), freeGamesRow(), gamePassRow(), ...cloudRow(), lunaRow(), ...gfnRow()];

const themeRows = (...ids: string[]) => ids.flatMap((id) => getThemeRows().filter((row) => row.id === id));
const homeRows = () => getHomeLookRows(getLayoutRows().find((row) => row.id === 'home_look')!);
const isHomeLook = (row: SettingsRow) => row.id === 'home_look';

/** Apparence : ce qui change tout d'un coup. Les détails ont leur page */
function appearanceRows(): SettingsRow[] {
  return [
    ...themeRows('theme', 'theme_shop'),
    ...homeRows().filter(isHomeLook),
    pageRow('home', t('settings.home_hint')),
    pageRow('colors', t('settings.colors_hint')),
    pageRow('layout', t('settings.layout_hint')),
    ...themeRows('theme_evening', 'dusk'),
    pageRow('boot', t('settings.boot_page_hint'))
  ];
}

function generalRows(): SettingsRow[] {
  return [
    pageRow('notifications', t('settings.notifications_hint')),
    {
      ...pageRow('launch', t('settings.launch_hint')),
      run: () => {
        openSettingsPage('launch');
        return loadSignIn();
      }
    },
    {
      ...pageRow('services', t('settings.services_hint')),
      run: () => {
        openSettingsPage('services');
        return loadMusicAccount();
      }
    },
    usageRow(),
    appUpdateSettingsRow(),
    languageRow(),
    { id: 'fullscreen', label: t('settings.toggle_fullscreen'), hint: t('settings.toggle_fullscreen_hint'), run: toggleFullscreenWindow },
    pageRow('backup', t('settings.backup_hint')),
    pageRow('pro', isPro() ? t('pro.row_active_hint') : t('pro.row_free_hint'))
  ];
}

function helpRows(): SettingsRow[] {
  return [
    { id: 'report', label: t('settings.report'), hint: t('settings.report_hint'), run: askReport },
    { id: 'tour', label: t('settings.tour'), hint: t('settings.tour_hint'), run: leaving(startTour) },
    { id: 'setup_wizard', label: t('settings.setup_wizard'), hint: t('settings.setup_wizard_hint'), run: leaving(openSetupWizard) },
    {
      id: 'logs',
      label: t('settings.open_logs'),
      hint: t('settings.open_logs_hint'),
      run: () => invokeBackend('open_logs').catch((err) => showToast(String(err), true))
    },
    pageRow('about', t('settings.about_hint'))
  ];
}

/** Une catégorie par question qu'on se pose, un écran chacune, le plus souvent changé en haut. Le reste est dans des pages */
export function getGlobalSettings(): SettingsCategory[] {
  const onTv = usageMode() === 'tv';
  return [
    { icon: 'general', label: t('settings.cat.general'), rows: generalRows() },
    ...(onTv ? [{ icon: 'tv', label: t('settings.cat.tv_image'), rows: screenRows() }] : []),
    {
      icon: 'sound',
      label: t('settings.cat.sound'),
      rows: [
        ...(onTv ? [setting('audio_device_id', { id: 'audio', label: t('settings.audio_output'), options: audioOptions() })] : []),
        ...getSoundRows()
      ]
    },
    { icon: 'pad', label: t('settings.cat.gamepad'), rows: padRows() },
    { icon: 'games', label: t('settings.cat.games'), rows: gamesRows() },
    { icon: 'appearance', label: t('settings.cat.appearance'), rows: appearanceRows() },
    { icon: 'accessibility', label: t('settings.cat.accessibility'), example: true, rows: accessibilityRows() },
    { icon: 'help', label: t('settings.cat.help'), rows: helpRows() }
  ];
}

/* Pages ouvertes par une ligne */

/** Ce que fait le PC, pas les jeux : l'allumage, la connexion à Windows et la veille */
const launchRows = (): SettingsRow[] => [
  ...getPowerOnRows(leaving(() => openSetupWizard('signin'))),
  setting('idle_sleep', { id: 'idle_sleep', label: t('settings.idle_sleep'), hint: t('settings.idle_sleep_hint'), toggle: true })
];

const backupRows = (): SettingsRow[] => [
  { id: 'export', label: proTag(t('transfer.export')), hint: t('transfer.export_hint'), run: () => requirePro() && askExport() },
  { id: 'import', label: proTag(t('transfer.import')), hint: t('transfer.import_hint'), run: () => requirePro() && askImport() }
];

function streamRows(): SettingsRow[] {
  const gp = state.globalProfile;
  if (!gp.stream_profile) {
    gp.stream_profile = {
      target_display: '',
      target_display_name: null,
      resolution: 'native',
      refresh_hz: 0,
      hdr_mode: 'keep',
      audio_device_id: 'keep',
      turn_off_desk_screens: true,
      exclude_from_desktop: true
    };
  }
  const sp = gp.stream_profile;
  const streamSetting = (key: keyof StreamProfile, rest: SettingsRow): SettingsRow => ({
    id: `stream_${key}`,
    value: sp[key],
    set: (value: SettingValue) => {
      sp[key] = value as never;
    },
    ...rest
  });
  return [
    {
      id: 'stream_display',
      label: t('settings.stream.display'),
      hint: t('settings.stream.display_hint'),
      value: sp.target_display || '',
      options: streamDisplayOptions(sp),
      set: (id: string) => {
        sp.target_display = id || '';
        const d = state.hardware.displays.find((x) => x.id === id);
        sp.target_display_name = d ? d.name : null;
      }
    },
    streamSetting('turn_off_desk_screens', { label: t('settings.stream.off_desk'), hint: t('settings.stream.off_desk_hint'), toggle: true }),
    streamSetting('exclude_from_desktop', {
      label: t('settings.stream.exclude_desk'),
      hint: t('settings.stream.exclude_desk_hint'),
      toggle: true
    }),
    streamSetting('resolution', { label: t('settings.resolution'), options: streamResolutionOptions(sp) }),
    streamSetting('refresh_hz', {
      label: t('settings.refresh_hz'),
      options: streamRefreshRates(sp).map((hz) => ({ value: hz, label: hz ? `${hz} Hz` : t('settings.stream.refresh_default') }))
    }),
    streamSetting('hdr_mode', { label: t('settings.hdr'), options: HDR_OPTIONS }),
    streamSetting('audio_device_id', { label: t('settings.audio_output'), options: audioOptions() }),
    {
      label: t('settings.stream.activate'),
      hint: t('settings.stream.activate_hint'),
      run: leaving(activateStreamModeHardware)
    },
    {
      label: t('settings.stream.copy_sunshine'),
      hint: t('settings.stream.copy_sunshine_hint'),
      run: copySunshineCommands
    }
  ];
}

function notificationRows(): SettingsRow[] {
  return [
    prefRow('notify', {
      id: 'notify',
      label: t('settings.notify'),
      hint: t('settings.notify_hint'),
      options: ['all', 'important', 'none'].map((value) => ({ value, label: t(`settings.notify.${value}`), sub: t(`settings.notify.${value}_sub`) }))
    }),
    setting('overlay_notifications', { label: t('settings.overlay_notifs'), hint: t('settings.overlay_notifs_hint'), toggle: true }),
    discordRow(),
    setting('show_whats_new', { id: 'whats_new', label: t('settings.whats_new'), hint: t('settings.whats_new_hint'), toggle: true }),
    {
      label: t('settings.test_notif'),
      hint: t('settings.test_notif_hint'),
      run: () => {
        invokeBackend('test_overlay_notification').catch(() => {});
      }
    }
  ];
}

/** La fenêtre de Windows, ou le retour à Vidéos. Null : elle a été refermée */
async function changeClipsFolder(cmd: 'clips_choose_folder' | 'clips_default_folder') {
  const place = await invokeBackend(cmd);
  if (!place) return;
  state.clipsPlace = place;
  state.clips = null; // la liste se relit dans tous les dossiers
  renderSettings();
  showToast(t('settings.clips.folder_changed', { folder: place.folder }), false, { kind: 'success' });
}

function clipFolderRows(): SettingsRow[] {
  const place = state.clipsPlace;
  if (!place) return [];
  return [
    {
      id: 'clips_folder',
      label: t('settings.clips.folder'),
      hint: place.missing ? t('settings.clips.folder_missing', { folder: place.instead }) : t('settings.clips.folder_hint'),
      text: place.folder,
      run: () => changeClipsFolder('clips_choose_folder')
    },
    ...(place.chosen
      ? [{ id: 'clips_folder_default', label: t('settings.clips.folder_default'), hint: place.instead, run: () => changeClipsFolder('clips_default_folder') }]
      : [])
  ];
}

const gestureRow = (kind: CaptureKind): SettingsRow => ({
  id: `gesture_${kind}`,
  label: t(`gesture.${kind}`),
  hint: t('gesture.row_hint'),
  text: capitalize(gestureText(kind, state.globalProfile, padFamily())),
  run: () => openGesture(kind, renderSettings)
});

/** Seulement si quelque chose a changé */
function gestureResetRow(): SettingsRow[] {
  const now = chosenGestures(state.globalProfile);
  if (JSON.stringify(now) === JSON.stringify(FIRST_GESTURES)) return [];
  return [
    {
      id: 'gesture_reset',
      label: t('gesture.reset'),
      hint: [gestureText('clip', FIRST_GESTURES, padFamily()), gestureText('image', FIRST_GESTURES, padFamily())].map(capitalize).join(' · '),
      run: async () => {
        Object.assign(state.globalProfile, FIRST_GESTURES);
        try {
          await invokeBackend('save_global_profile', { profile: state.globalProfile });
        } catch (err) {
          Object.assign(state.globalProfile, now);
          showToast(String(err), true);
        }
        renderSettings();
      }
    }
  ];
}

function clipRows(): SettingsRow[] {
  return [
    setting('clips_enabled', {
      id: 'clips',
      label: t('settings.clips.enabled'),
      hint: t('settings.clips.enabled_hint'),
      toggle: true
    }),
    setting('clips_seconds', {
      label: t('settings.clips.duration'),
      options: [30, 60, 120, 300].map((v) => ({ value: v, label: v < 60 ? `${v} s` : `${v / 60} min` }))
    }),
    setting('clips_height', {
      label: t('settings.clips.quality'),
      options: [
        { value: 1080, label: '1080p' },
        { value: 1440, label: '1440p' },
        { value: 2160, label: '4K' }
      ]
    }),
    ...clipFolderRows(),
    gestureRow('clip'),
    gestureRow('image'),
    ...gestureResetRow(),
    ...(state.clipStatus?.share_button
      ? [setting('clip_share_button', { id: 'clip_share_button', label: t('settings.clips.share'), hint: t('settings.clips.share_hint'), toggle: true })]
      : []),
    {
      label: t('settings.clips.view'),
      hint: state.usingPad
        ? t('settings.clips.view_hint_pad', { ...captureWords(state.globalProfile, padFamily()), guide: padLabels().guide })
        : t('settings.clips.view_hint_kb', captureWords(state.globalProfile, padFamily())),
      run: openClips
    }
  ];
}

/** Ce que chaque service ajoute. Son nom suffit : la clé à créer n'est demandée que dans sa page */
function serviceRows(): SettingsRow[] {
  const gp = state.globalProfile;
  const row = (id: string, label: string, hint: string, text: string): SettingsRow => ({ id, label, hint, text, page: true, run: () => openSettingsPage(id) });
  return [
    row('service-spotify', 'Spotify', t('services.spotify'), spotifyText()),
    row('service-sgdb', 'SteamGridDB', t('settings.lib.sgdb_hint'), gp.steamgriddb_api_key ? t('profile.key_saved') : t('profile.not_connected')),
    row('service-igdb', 'IGDB', t('services.igdb'), igdbReady() ? t('profile.key_saved') : t('profile.not_connected')),
    ...getAchievementServiceRows()
  ];
}

function servicePages(): SettingsCategory[] {
  const gp = state.globalProfile;
  return [
    getSpotifyPage(),
    {
      id: 'service-sgdb',
      label: 'SteamGridDB',
      rows: [
        {
          id: 'sgdb',
          label: t('settings.lib.sgdb'),
          hint: t('settings.lib.sgdb_hint'),
          text: gp.steamgriddb_api_key ? t('settings.saved_fem') : t('settings.none_fem'),
          input: { secret: true, hasSaved: Boolean(gp.steamgriddb_api_key), current: '', note: t('settings.lib.sgdb_note'), save: saveSgdbKey }
        }
      ]
    },
    { id: 'service-igdb', label: 'IGDB', rows: getIgdbRows() },
    ...getAchievementServicePages()
  ];
}

function aboutRows(): SettingsRow[] {
  return [
    { id: 'about-version', label: t('settings.about.version'), text: `Vesper ${state.appUpdate.current_version}` },
    {
      id: 'about-privacy',
      label: t('settings.about.privacy'),
      hint: t('settings.about.privacy_hint'),
      text: t('settings.about.privacy_value')
    },
    {
      id: 'about-sources',
      label: t('settings.about.sources'),
      hint: t('settings.about.sources_hint'),
      text: 'Steam · Xbox · SteamGridDB · IGDB · LRCLIB'
    },
    {
      id: 'about-fonts',
      label: t('settings.about.fonts'),
      hint: t('settings.about.fonts_hint'),
      text: 'Sora · IBM Plex Mono'
    },
    {
      id: 'about-tech',
      label: t('settings.about.tech'),
      hint: t('settings.about.tech_hint'),
      text: 'Tauri 2 · Rust'
    }
  ];
}

export function getSettingsPages(): SettingsCategory[] {
  return [
    { id: 'storage', label: t('settings.cat.storage'), storage: true, rows: [] },
    { id: 'collections', label: t('settings.cat.collections'), note: t('settings.collections_note'), rows: getCollectionRows() },
    {
      id: 'clips',
      label: t('settings.cat.clips'),
      note: state.clipStatus && !state.clipStatus.available ? state.clipStatus.message : '',
      rows: clipRows()
    },
    { id: 'online', label: t('settings.cat.online'), rows: onlineRows() },
    { id: 'picture', label: t('settings.cat.picture'), note: t('settings.note.picture'), rows: imageRows() },
    { id: 'colors', label: t('settings.cat.colors'), rows: themeRows('accent', 'ambilight', 'outline', 'frame') },
    { id: 'boot', label: t('settings.cat.boot'), rows: getBootRows() },
    { id: 'home', label: t('settings.cat.home'), rows: [...homeRows().filter((row) => !isHomeLook(row)), brandRow()] },
    { id: 'layout', label: t('settings.cat.layout'), rows: getLayoutRows().filter((row) => !isHomeLook(row)) },
    { id: 'backup', label: t('settings.cat.backup'), rows: backupRows() },
    { id: 'notifications', label: t('settings.cat.notifications'), rows: notificationRows() },
    { id: 'launch', label: t('settings.cat.launch'), rows: launchRows() },
    { id: 'stream', label: t('settings.cat.stream'), note: t('settings.stream.note'), rows: streamRows() },
    { id: 'emulation', label: t('settings.cat.emulation'), note: t('settings.emulation_note'), rows: getEmulationRows() },
    { id: 'services', label: t('settings.cat.services'), note: t('services.note'), rows: serviceRows() },
    { id: 'pro', label: t('settings.cat.pro'), note: t('pro.note'), rows: getProRows() },
    { id: 'about', label: t('settings.cat.about'), note: t('settings.about_note'), rows: aboutRows() },
    ...servicePages()
  ];
}

async function saveSgdbKey(key: string) {
  await invokeBackend('save_steamgriddb_key', { apiKey: key });
  state.globalProfile.steamgriddb_api_key = key || null;
  showToast(key ? t('settings.lib.sgdb_saved') : t('settings.lib.sgdb_cleared'), false, { kind: 'success' });
}

async function copySunshineCommands() {
  try {
    const cmds = await invokeBackend('stream_sunshine_commands');
    const text = `Do : ${cmds!.do_command}\nUndo : ${cmds!.undo_command}`;
    if (navigator.clipboard && navigator.clipboard.writeText) {
      await navigator.clipboard.writeText(text);
      showToast(t('settings.stream.sunshine_copied'), false, { kind: 'success' });
    } else {
      showToast(text);
    }
  } catch (err) {
    showToast(String(err), true);
  }
}
