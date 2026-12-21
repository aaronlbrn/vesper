/* Réglages de Vesper */
import { appUpdateSettingsRow } from './app-update.js';
import { getCollectionRows } from './collections.js';
import { checkPadConflicts, padLabels } from './controller-help.js';
import { getIgdbRows } from './durations.js';
import { invokeBackend } from './backend.js';
import { openClips } from './clips.js';
import { BUTTON_STYLE_LABELS, BUTTON_STYLE_MODES, DPI_OPTIONS } from './constants.js';
import {
  audioOptions,
  availableRefreshRates,
  displayOptions,
  findDisplay,
  resolutionOptions,
  streamDisplayOptions,
  streamRefreshRates
} from './displays.js';
import { getEmulationRows } from './emulation.js';
import { showToast } from './feedback.js';
import { getHiddenGames } from './games.js';
import { t } from './i18n.js';
import { applyHandheldMode, refreshBrightness, refreshSystemBattery } from './handheld.js';
import { renderStage } from './home.js';
import { openAddGame, openLibraryModal, rescanAllStores } from './library.js';
import { closeSettings } from './settings.js';
import { HDR_OPTIONS } from './settings-game.js';
import { openSetupWizard } from './setup.js';
import { state } from './state.js';
import { getThemeRows } from './theme.js';
import { startTour } from './tour.js';
import { activateStreamModeHardware, toggleFullscreenWindow } from './tv.js';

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

export function getGlobalSettings() {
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
  const display = findDisplay(gp.target_display);
  const setting = (key, rest) => ({
    value: gp[key],
    set: (value) => {
      gp[key] = value;
    },
    ...rest
  });
  const streamSetting = (key, rest) => ({
    value: sp[key],
    set: (value) => {
      sp[key] = value;
    },
    ...rest
  });
  const found = state.watchedCandidates.count;
  const hidden = getHiddenGames().length;
  const desktopOnly = Boolean(gp.desktop_only);
  const handheldMode = Boolean(gp.handheld_mode);
  const noTvMode = desktopOnly || handheldMode;
  const usageMode = handheldMode ? 'handheld' : desktopOnly ? 'desktop' : 'tv';
  return [
    {
      label: handheldMode ? t('settings.cat.handheld') : desktopOnly ? t('settings.cat.desktop_only') : t('settings.cat.tv'),
      note: handheldMode
        ? t('settings.note.handheld')
        : desktopOnly
          ? t('settings.note.desktop_only')
          : t('settings.note.tv'),
      rows: [
        {
          id: 'usage_mode',
          label: t('settings.usage_mode'),
          hint: t('settings.usage_mode_hint'),
          value: usageMode,
          options: [
            { value: 'tv', label: t('settings.usage.tv'), sub: t('settings.usage.tv_sub') },
            { value: 'handheld', label: t('settings.usage.handheld'), sub: t('settings.usage.handheld_sub') },
            { value: 'desktop', label: t('settings.usage.desktop'), sub: t('settings.usage.desktop_sub') }
          ],
          set: (mode) => {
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
        },
        ...(noTvMode
          ? []
          : [
              {
                id: 'display',
                label: t('settings.tv_display'),
                value: display && display.id,
                options: displayOptions(),
                set: (id) => {
                  const d = state.hardware.displays.find((x) => x.id === id);
                  if (!d) return; // télé débranchée : garder son nom
                  gp.target_display = id;
                  gp.target_display_name = d.name;
                }
              },
              setting('multi_monitor_mode', { label: t('settings.desk_screens'), options: deskScreensOptions() }),
              setting('audio_device_id', { id: 'audio', label: t('settings.audio_output'), options: audioOptions() }),
              setting('resolution', { id: 'resolution', label: t('settings.resolution'), options: resolutionOptions() }),
              setting('refresh_hz', {
                label: t('settings.refresh_hz'),
                options: availableRefreshRates().map((hz) => ({ value: hz, label: hz ? `${hz} Hz` : t('settings.refresh_tv_default') }))
              }),
              setting('hdr_mode', { label: t('settings.hdr'), options: HDR_OPTIONS }),
              setting('dpi_scale', {
                label: t('settings.dpi_scale'),
                options: DPI_OPTIONS.map((v) => ({ value: v, label: v ? `${v} %` : t('settings.keep_unchanged') }))
              })
            ])
      ]
    },
    {
      label: t('settings.cat.stream'),
      note: t('settings.stream.note'),
      rows: [
        {
          id: 'stream_display',
          label: t('settings.stream.display'),
          hint: t('settings.stream.display_hint'),
          value: sp.target_display || '',
          options: streamDisplayOptions(sp),
          set: (id) => {
            sp.target_display = id || '';
            const d = state.hardware.displays.find((x) => x.id === id);
            sp.target_display_name = d ? d.name : null;
          }
        },
        streamSetting('turn_off_desk_screens', {
          label: t('settings.stream.off_desk'),
          hint: t('settings.stream.off_desk_hint'),
          toggle: true
        }),
        streamSetting('exclude_from_desktop', {
          label: t('settings.stream.exclude_desk'),
          hint: t('settings.stream.exclude_desk_hint'),
          toggle: true
        }),
        streamSetting('resolution', { label: t('settings.resolution'), options: resolutionOptions() }),
        streamSetting('refresh_hz', {
          label: t('settings.refresh_hz'),
          options: streamRefreshRates(sp).map((hz) => ({ value: hz, label: hz ? `${hz} Hz` : t('settings.stream.refresh_default') }))
        }),
        streamSetting('hdr_mode', { label: t('settings.hdr'), options: HDR_OPTIONS }),
        streamSetting('audio_device_id', { label: t('settings.audio_output'), options: audioOptions() }),
        {
          label: t('settings.stream.activate'),
          hint: t('settings.stream.activate_hint'),
          run: () => {
            closeSettings();
            activateStreamModeHardware();
          }
        },
        {
          label: t('settings.stream.copy_sunshine'),
          hint: t('settings.stream.copy_sunshine_hint'),
          run: copySunshineCommands
        }
      ]
    },
    { label: t('settings.cat.appearance'), rows: getThemeRows() },
    {
      label: t('settings.cat.gamepad'),
      rows: [
        setting('button_style', {
          id: 'buttons',
          label: t('settings.buttons'),
          options: BUTTON_STYLE_MODES.map((v) => ({ value: v, label: BUTTON_STYLE_LABELS[v] }))
        }),
        setting('guide_wake_enabled', {
          label: t('settings.guide_wake'),
          hint: t('settings.guide_wake_hint', {
            guide: padLabels(true).guide.replace(/^./, (c) => c.toUpperCase()),
            tvCombo: padLabels(true).tvCombo
          }),
          toggle: true
        }),
        setting('menu_vibrations', {
          label: t('settings.menu_vibrations'),
          hint: t('settings.menu_vibrations_hint'),
          toggle: true
        }),
        setting('dualsense_effects', {
          label: t('settings.dualsense'),
          hint: t('settings.dualsense_hint'),
          toggle: true
        }),
        {
          label: t('settings.pad_conflicts'),
          text:
            state.padConflicts && state.padConflicts.length
              ? state.padConflicts.map((c) => c.app_name).join(', ')
              : t('settings.pad_conflicts_none'),
          hint:
            state.padConflicts && state.padConflicts.length
              ? state.padConflicts[0].advice
              : t('settings.pad_conflicts_hint', {
                  combo: `${padLabels(true).lb} + ${padLabels(true).rb} + ${padLabels(true).menu}`
                }),
          run: async () => {
            const list = await checkPadConflicts(false);
            if (list.length) {
              showToast(t('settings.pad_conflicts_found_toast', { app: list[0].app_name, advice: list[0].advice }), false, {
                kind: 'pad',
                title: t('settings.pad_conflicts_found_title', { app: list[0].app_name }),
                body: list[0].advice
              });
            } else {
              showToast(t('settings.pad_conflicts_none_toast'));
            }
          }
        },
        setting('overlay_notifications', {
          label: t('settings.overlay_notifs'),
          hint: t('settings.overlay_notifs_hint'),
          toggle: true
        }),
        setting('discord_rpc_enabled', {
          label: t('settings.discord_rpc'),
          hint: gp.discord_client_id
            ? t('settings.discord_rpc_hint')
            : t('settings.discord_rpc_missing_hint'),
          toggle: true
        }),
        {
          label: t('settings.test_notif'),
          hint: t('settings.test_notif_hint'),
          run: () => {
            invokeBackend('test_overlay_notification').catch(() => {});
          }
        },
        setting('global_hotkeys_enabled', {
          label: t('settings.hotkeys'),
          hint:
            gp.global_hotkeys_enabled && state.hotkeyWarning
              ? state.hotkeyWarning
              : t('settings.hotkeys_hint'),
          toggle: true
        })
      ]
    },
    {
      label: t('settings.cat.launch'),
      rows: [
        ...(noTvMode
          ? []
          : [
              setting('desktop_launch_mode', {
                label: t('settings.desktop_launch'),
                value: gp.desktop_launch_mode || 'ask',
                options: desktopLaunchOptions()
              }),
              setting('after_game_close', { label: t('settings.after_close'), options: afterCloseOptions() })
            ]),
        {
          label: t('settings.start_with_windows'),
          hint:
            gp.start_with_windows && gp.start_in_foreground
              ? t('settings.start_with_windows_fg_hint')
              : t('settings.start_with_windows_tray_hint'),
          value: Boolean(gp.start_with_windows),
          toggle: true,
          set: (value) => {
            gp.start_with_windows = Boolean(value);
            if (!value) gp.start_in_foreground = false;
          }
        },
        {
          label: t('settings.start_in_foreground'),
          hint: t('settings.start_in_foreground_hint'),
          value: Boolean(gp.start_with_windows && gp.start_in_foreground),
          toggle: true,
          set: (value) => {
            gp.start_in_foreground = Boolean(value);
            if (value) gp.start_with_windows = true;
          }
        },
        { label: t('settings.toggle_fullscreen'), hint: t('settings.toggle_fullscreen_hint'), run: toggleFullscreenWindow },
        appUpdateSettingsRow(),
        {
          label: t('settings.tour'),
          hint: t('settings.tour_hint'),
          run: () => {
            closeSettings();
            startTour();
          }
        },
        {
          label: t('settings.setup_wizard'),
          hint: t('settings.setup_wizard_hint'),
          run: () => {
            closeSettings();
            openSetupWizard();
          }
        },
        {
          label: t('settings.open_logs'),
          hint: t('settings.open_logs_hint'),
          run: () => invokeBackend('open_logs').catch((err) => showToast(String(err), true))
        }
      ]
    },
    {
      label: t('settings.cat.clips'),
      note: state.clipStatus && !state.clipStatus.available ? state.clipStatus.message : '',
      rows: [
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
        {
          label: t('settings.clips.view'),
          hint: state.usingPad
            ? t('settings.clips.view_hint_pad', { create: padLabels().create, guide: padLabels().guide })
            : t('settings.clips.view_hint_kb'),
          run: openClips
        }
      ]
    },
    {
      label: t('settings.cat.emulation'),
      note: t('settings.emulation_note'),
      rows: getEmulationRows()
    },
    { label: t('settings.cat.collections'), note: t('settings.collections_note'), rows: getCollectionRows() },
    { label: t('settings.cat.storage'), storage: true, rows: [] },
    {
      label: t('settings.cat.library'),
      rows: [
        {
          label: t('settings.lib.rescan'),
          run: () => {
            closeSettings();
            rescanAllStores();
          }
        },
        {
          label: t('settings.lib.add'),
          hint: found
            ? t(found > 1 ? 'settings.lib.add_found_many' : 'settings.lib.add_found_one', { count: found })
            : t('settings.lib.add_hint'),
          run: () => {
            closeSettings();
            openAddGame();
          }
        },
        {
          label: t('settings.lib.hidden'),
          text: hidden ? String(hidden) : t('settings.none'),
          run: () => {
            closeSettings();
            openLibraryModal('hidden', null);
          }
        },
        {
          id: 'sgdb',
          label: t('settings.lib.sgdb'),
          hint: t('settings.lib.sgdb_hint'),
          text: gp.steamgriddb_api_key ? t('settings.saved_fem') : t('settings.none_fem'),
          input: {
            secret: true,
            hasSaved: Boolean(gp.steamgriddb_api_key),
            current: '',
            note: t('settings.lib.sgdb_note'),
            save: saveSgdbKey
          }
        },
        ...getIgdbRows()
      ]
    },
    {
      label: t('settings.cat.advanced'),
      rows: [
        {
          id: 'discord_client_id',
          label: t('settings.adv.discord_id'),
          hint: t('settings.adv.discord_id_hint'),
          text: gp.discord_client_id ? gp.discord_client_id : t('settings.unset'),
          input: {
            current: gp.discord_client_id || '',
            maxLength: 24,
            note: t('settings.adv.discord_id_note'),
            save: saveDiscordClientId
          }
        }
      ]
    }
  ];
}

async function saveSgdbKey(key) {
  await invokeBackend('save_steamgriddb_key', { apiKey: key });
  state.globalProfile.steamgriddb_api_key = key || null;
  showToast(key ? t('settings.lib.sgdb_saved') : t('settings.lib.sgdb_cleared'));
}

async function saveDiscordClientId(raw) {
  const clean = (raw || '').trim();
  if (clean && !/^\d{15,24}$/.test(clean)) {
    throw new Error(t('settings.adv.discord_id_invalid'));
  }
  state.globalProfile.discord_client_id = clean || null;
  await invokeBackend('save_global_profile', { profile: state.globalProfile });
  showToast(clean ? t('settings.adv.discord_id_saved') : t('settings.adv.discord_id_cleared'));
}

async function copySunshineCommands() {
  try {
    const cmds = await invokeBackend('stream_sunshine_commands');
    const text = `Do : ${cmds.do_command}\nUndo : ${cmds.undo_command}`;
    if (navigator.clipboard && navigator.clipboard.writeText) {
      await navigator.clipboard.writeText(text);
      showToast(t('settings.stream.sunshine_copied'));
    } else {
      showToast(text);
    }
  } catch (err) {
    showToast(String(err), true);
  }
}
