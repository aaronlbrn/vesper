/* Centre de contrôle façon PlayStation 5 (bouton PS / Guide) */
import { patchHtml } from './patch-html.js';
import { syncAmbienceVeil } from './ambience.js';
import { HOLD_MS, saveLayout } from './arrange.js';
import { installAppUpdate } from './app-update.js';
import { invokeBackend } from './backend.js';
import type { CommandWithoutArgs } from './backend.js';
import { afterBoot } from './boot.js';
import { bluetoothSummary, getBluetoothItems, loadBluetooth } from './bluetooth.js';
import { clipLength, getClipItems, openClips } from './clips.js';
import { askToClose, closeGame } from './close-game.js';
import { openConfirmModal } from './confirm.js';
import { BUTTON_STYLE_LABELS } from './constants.js';
import { arrangedDock, dockEditHtml, dockEditNote, isDockHidden, moveDockIcon, resetDock, toggleDockIcon } from './dock-edit.js';
import { batteryText, closeKeyboard, padHintsHtml, padLabels, refreshBattery } from './controller-help.js';
import { claimFeedback, feedback, refreshGlyphs, sayDone, setBusy, setUsingPad, showToast, withFeedback } from './feedback.js';
import { capitalize, escapeHtml, formatBytes, formatHz, formatPlayed, formatWhen, formatRes, formatTime, isLowBattery, safeColor, safeCssUrl } from './format.js';
import { closeGalaxy } from './galaxy.js';
import { closeGesture } from './gesture-recorder.js';
import { closePadTest } from './pad-test.js';
import { sayGoodNight } from './good-night.js';
import { getVisibleGames } from './games.js';
import { getBrightnessItems, isNoTvMode, refreshBrightness, refreshSystemBattery, systemBatteryText } from './handheld.js';
import { avatarHtml } from './header.js';
import { goHome, renderStage } from './home.js';
import { t, tCount } from './i18n.js';
import { isPro, proTag, requirePro } from './pro.js';
import { loopStep } from './navigation.js';
import { closeLaunchScreen, launchGame, replaceRunningGame } from './launch.js';
import { getMusicItems, nowPlayingHtml, refreshMusic, syncMusicProgressTicker } from './music.js';
import { markLogSeen, readLog, unreadCount } from './notif-log.js';
import { clearNotifs, getNotifItems, notifSubtitle } from './notif-page.js';
import { prefersReducedMotion } from './prefs.js';
import { lastPlayed, playedSeconds, playedThisWeek } from './play-time.js';
import { achievementsOfGame, isPlatinumProgress, nextAchievements, openAchievements } from './profile.js';
import { keepOverGameUntil, setOverGame } from './over-game.js';
import { closeSettings, openSettings } from './settings.js';
import { getOutputItems, getSoundItems, loadSound } from './sound.js';
import { hasTauri, state } from './state.js';
import { minimizeToDesktop, toggleTvModeHardware } from './tv.js';
import { toggleNight } from './night.js';
import { closePrices } from './deal-prices.js';
import { closeGifts } from './free-games.js';
import { lockAfterSleep } from './player-lock.js';
import { closeWho, openWho } from './players.js';
import { getNightLightItems, getTimerItems, powerTimerRow, powerTimerText } from './power-timer.js';
import { isUpdating, updatesSummary } from './updates.js';
import { closeShop } from './theme-shop.js';
import { closeYear } from './year.js';
import { boxOf } from './tv-margin.js';
import type { ConfirmOptions, DockItem, Game, QuickCard, QuickItem, QuickMenuState } from './types.js';
import type { Commands, GuideEvent, PadBattery } from './backend-types.js';

type QuickMenu = Omit<QuickMenuState, 'dockIds'> & {
  dockIds?: string[] | null;
  showAll?: boolean;
  canShowAll?: boolean;
};

const PS_ICONS = {
  home: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.85" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M3.5 10.8 12 4l8.5 6.8"/><path d="M5.5 9.6V19a1.2 1.2 0 0 0 1.2 1.2h4v-5.2h2.6v5.2h4A1.2 1.2 0 0 0 18.5 19V9.6"/></svg>',
  switcher: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.85" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><rect x="3" y="5" width="13" height="10" rx="2"/><path d="M8 19h11a2 2 0 0 0 2-2V9"/></svg>',
  tv: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.85" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><rect x="2.5" y="4.5" width="19" height="12.5" rx="2"/><path d="M8.5 20h7"/></svg>',
  desk: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.85" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><rect x="3" y="4" width="18" height="12" rx="2"/><path d="M12 16v4M8 20h8"/></svg>',
  sound: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.85" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M4 9.5h3.5l4.5-4v13l-4.5-4H4z"/><path d="M16 9a4 4 0 0 1 0 6M18.6 6.4a7.6 7.6 0 0 1 0 11.2"/></svg>',
  muted: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.85" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M4 9.5h3.5l4.5-4v13l-4.5-4H4z"/><path d="m16 9.5 5 5m0-5-5 5"/></svg>',
  music: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.85" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M9 18V5l11-2v13"/><circle cx="6" cy="18" r="3"/><circle cx="17" cy="16" r="3"/></svg>',
  clips: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.85" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><rect x="3" y="6" width="14" height="12" rx="2.2"/><path d="m17 10 4-2.5v9L17 14"/></svg>',
  updates: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.95" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M12 4v11m0 0-4-4m4 4 4-4M4 19h16"/></svg>',
  image: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.85" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><rect x="2.5" y="4" width="19" height="16" rx="2.2"/><path d="M6.5 11V8h3M17.5 13v3h-3"/></svg>',
  brightness: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.85" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><circle cx="12" cy="12" r="4"/><path d="M12 2.5v2.2M12 19.3v2.2M4.9 4.9l1.6 1.6M17.5 17.5l1.6 1.6M2.5 12h2.2M19.3 12h2.2M4.9 19.1l1.6-1.6M17.5 6.5l1.6-1.6"/></svg>',
  pad: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M6.5 7.5h11a4 4 0 0 1 3.9 4.8l-.9 4.2a2.5 2.5 0 0 1-4.3 1.1L14.5 16h-5l-1.7 1.6a2.5 2.5 0 0 1-4.3-1.1l-.9-4.2A4 4 0 0 1 6.5 7.5z"/><path d="M8.5 10.5v3M7 12h3M15.5 11.2h.01M17.2 12.8h.01"/></svg>',
  bluetooth: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="m7 7 10 10-5 4V3l5 4L7 17"/></svg>',
  power: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.95" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M12 3.5v8"/><path d="M6.6 6.8a7.5 7.5 0 1 0 10.8 0"/></svg>',
  night: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.85" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M20 14.2A8.2 8.2 0 0 1 9.8 4a8.2 8.2 0 1 0 10.2 10.2z"/></svg>',
  notifs: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.85" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M6 9.5a6 6 0 0 1 12 0c0 5 2 6.5 2 6.5H4s2-1.5 2-6.5z"/><path d="M10 19.5a2.2 2.2 0 0 0 4 0"/></svg>',
  play: '<svg viewBox="0 0 24 24" fill="currentColor" aria-hidden="true"><path d="M7.5 5.2v13.6a.9.9 0 0 0 1.4.75l10.6-6.8a.9.9 0 0 0 0-1.5L8.9 4.45a.9.9 0 0 0-1.4.75z"/></svg>',
  close: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" aria-hidden="true"><path d="m6 6 12 12m0-12L6 18"/></svg>'
};

const POPOVER_META: Record<string, { titleKey: string; icon: string }> = {
  game: { titleKey: 'quick.switcher', icon: PS_ICONS.switcher },
  sound: { titleKey: 'quick.sound', icon: PS_ICONS.sound },
  output: { titleKey: 'quick.output', icon: PS_ICONS.sound },
  brightness: { titleKey: 'quick.brightness', icon: PS_ICONS.brightness },
  music: { titleKey: 'quick.music', icon: PS_ICONS.music },
  clips: { titleKey: 'quick.clips_captures', icon: PS_ICONS.clips },
  pad: { titleKey: 'quick.accessories', icon: PS_ICONS.pad },
  bluetooth: { titleKey: 'quick.bluetooth', icon: PS_ICONS.bluetooth },
  power: { titleKey: 'quick.power', icon: PS_ICONS.power },
  timer: { titleKey: 'timer.title', icon: PS_ICONS.power },
  night_light: { titleKey: 'timer.night_light', icon: PS_ICONS.night },
  notifs: { titleKey: 'quick.notifs', icon: PS_ICONS.notifs }
};

// Pages ouvertes depuis une autre, et non depuis le dock
const PARENT_PAGE: Record<string, string> = { output: 'sound', timer: 'power', night_light: 'power' };
const dockPage = (page: string | undefined) => PARENT_PAGE[page!] || page;
const redrawMenu = () => state.quickMenu.open && renderQuickMenu();

function findGameByTitle(title: string | null) {
  if (!title) return null;
  const low = title.toLowerCase();
  return state.games.find((g) => g.title && g.title.toLowerCase() === low) || null;
}

// Sans l'heure de fin, on ne sait pas si le mode nuit sera encore là demain
function nightLine() {
  const { night } = state;
  if (!night) return t('quick.night_sub');
  if (!night.until) return t('quick.enabled');
  const time = formatTime(new Date(night.until));
  return t('quick.night_until', { time });
}

const getDockItems = () => arrangedDock(allDockItems());

/** `useful` : une icône d'habitude mise de côté, qui sert en ce moment */
function allDockItems(): DockItem[] {
  const gp = state.globalProfile;
  const isTv = Boolean(state.tvStatus && state.tvStatus.tv_mode_active);
  const { resumeTitle, volume } = state.quickMenu;
  const unread = unreadCount();
  const items: DockItem[] = [];

  const switcher: DockItem = {
    id: 'game',
    pageId: 'game',
    label: t('quick.switcher'),
    sub: resumeTitle || t('home.row.recent'),
    icon: PS_ICONS.switcher,
    activeDot: Boolean(resumeTitle),
    keepOpen: true,
    run: () => showQuickPage('game')
  };
  if (resumeTitle) items.push(switcher);

  const noTvMode = isNoTvMode();
  const handheldMode = Boolean(gp.handheld_mode);
  items.push(
    {
      id: 'home',
      label: t('quick.home'),
      sub: t('quick.home_sub'),
      icon: PS_ICONS.home,
      run: goHome
    },
    ...(!resumeTitle && recentGames(null).length ? [switcher] : []),
    ...(noTvMode && !isTv
      ? []
      : [
          isTv
            ? {
                id: 'tv',
                label: t('quick.desk'),
                sub: t('quick.desk_sub'),
                icon: PS_ICONS.desk,
                activeDot: true,
                run: toggleTvModeHardware
              }
            : {
                id: 'tv',
                label: t('quick.tv'),
                sub: t('quick.tv_sub'),
                icon: PS_ICONS.tv,
                run: toggleTvModeHardware
              }
        ]),
    {
      id: 'sound',
      pageId: 'sound',
      label: t('quick.sound'),
      sub: !volume ? t('quick.sound_sub') : volume.muted ? t('sound.muted') : `${volume.percent}\u00a0%`,
      icon: volume && volume.muted ? PS_ICONS.muted : PS_ICONS.sound,
      keepOpen: true,
      run: () => showQuickPage('sound')
    }
  );

  if (handheldMode || (state.brightness && state.brightness.supported)) {
    items.push({
      id: 'brightness',
      pageId: 'brightness',
      label: t('quick.brightness'),
      sub: state.brightness && state.brightness.supported ? `${state.brightness.percent}\u00a0%` : t('quick.screen'),
      icon: PS_ICONS.brightness,
      useful: handheldMode,
      keepOpen: true,
      run: () => showQuickPage('brightness')
    });
  }

  if (state.music.installed || state.music.now) {
    items.push({
      id: 'music',
      pageId: 'music',
      label: t('quick.music'),
      sub: state.music.now ? state.music.now.title || state.music.now.app_name || t('quick.music') : t('music.player_fallback'),
      icon: PS_ICONS.music,
      activeDot: Boolean(state.music.now && state.music.now.playing),
      keepOpen: true,
      run: () => showQuickPage('music')
    });
  }

  if (resumeTitle || gp.clips_enabled) {
    items.push({
      id: 'clips',
      pageId: 'clips',
      label: t('quick.clips'),
      sub: resumeTitle && gp.clips_enabled ? t('quick.clips_keep', { length: clipLength() }) : t('quick.clips_sub'),
      icon: PS_ICONS.clips,
      useful: Boolean(resumeTitle && gp.clips_enabled),
      keepOpen: Boolean(resumeTitle),
      run: () => (resumeTitle ? showQuickPage('clips') : openClips())
    });
  }

  if (state.updates.length) {
    items.push({
      id: 'updates',
      label: state.updates.some(isUpdating) ? t('quick.downloads') : t('quick.updates'),
      sub: updatesSummary(),
      icon: PS_ICONS.updates,
      useful: state.updates.some(isUpdating),
      badge: state.updates.length > 9 ? '9+' : String(state.updates.length),
      run: () => openSettings('updates')
    });
  }

  if (!resumeTitle && !noTvMode) {
    items.push({
      id: 'image',
      label: t('quick.image'),
      sub: `${formatRes(gp.resolution)} · ${formatHz(gp.refresh_hz)}`,
      icon: PS_ICONS.image,
      run: () => openSettings('global', 'resolution')
    });
  }

  items.push(
    {
      id: 'bluetooth',
      pageId: 'bluetooth',
      label: t('quick.bluetooth'),
      sub: bluetoothSummary(),
      icon: PS_ICONS.bluetooth,
      activeDot: Boolean(state.bluetooth && state.bluetooth.devices && state.bluetooth.devices.some((d) => d.connected)),
      useful: Boolean(state.bluetooth && (state.bluetooth.scanning || state.bluetooth.busyAddress)),
      keepOpen: true,
      run: () => showQuickPage('bluetooth')
    },
    {
      id: 'pad',
      pageId: 'pad',
      label: t('quick.pad'),
      sub: state.padBattery
        ? t('quick.battery', { value: batteryText(state.padBattery) })
        : BUTTON_STYLE_LABELS[gp.button_style] || t('quick.auto'),
      icon: PS_ICONS.pad,
      battery: state.padBattery,
      keepOpen: true,
      run: () => showQuickPage('pad')
    },
    {
      id: 'night',
      label: t('quick.night'),
      sub: nightLine(),
      icon: PS_ICONS.night,
      activeDot: Boolean(state.night),
      useful: Boolean(state.night),
      keepOpen: true,
      run: toggleNight
    },
    {
      id: 'notifs',
      pageId: 'notifs',
      label: t('quick.notifs'),
      sub: unread ? tCount(unread, 'notifs.unread_one', 'notifs.unread_many') : t('quick.notifs_sub'),
      icon: PS_ICONS.notifs,
      hasNews: unread > 0,
      useful: unread > 0,
      keepOpen: true,
      run: () => showQuickPage('notifs')
    },
    {
      id: 'profile',
      label: state.profile.name || t('quick.profile'),
      sub: t('quick.profile_sub'),
      avatar: true,
      run: () => openSettings('profile')
    },
    {
      id: 'power',
      pageId: 'power',
      label: t('quick.power'),
      sub: powerTimerText() || t('quick.power_sub'),
      icon: PS_ICONS.power,
      activeDot: Boolean(state.powerTimer),
      keepOpen: true,
      run: () => showQuickPage('power')
    }
  );

  return items;
}

const artOf = (game: Game | null | undefined) => (game && (game.hero_data_url || game.cover_data_url)) || null;

function displayCard(isTv: boolean) {
  const { resolution, refresh_hz: hz } = state.globalProfile;
  return {
    id: 'display',
    eyebrow: isTv ? t('quick.card.tv_active_eyebrow') : t('quick.card.desk_mode_eyebrow'),
    title: isTv ? t('quick.card.return_desk') : t('header.switch_tv'),
    sub: `${formatRes(resolution)} · ${formatHz(hz)}`,
    confirmLabel: isTv ? t('quick.desk') : t('quick.tv'),
    run: toggleTvModeHardware
  };
}

const DISK_LOW = 0.1;
/** Un grand disque a encore de la place pour plusieurs jeux à moins de 10 % */
const DISK_LOW_BYTES = 100e9;

/** Le disque de jeux le plus rempli, s'il l'est presque entièrement */
function fullDrive() {
  return (state.quickMenu.drives || [])
    .filter((d) => d.free_bytes < Math.min(d.total_bytes * DISK_LOW, DISK_LOW_BYTES))
    .sort((a, b) => a.free_bytes - b.free_bytes)[0];
}

function getActivityCards(): QuickCard[] {
  const isTv = Boolean(state.tvStatus && state.tvStatus.tv_mode_active);
  const { resumeTitle } = state.quickMenu;
  const cards: QuickCard[] = [];

  if (state.tvStatus && state.tvStatus.pending_crash_recovery) {
    cards.push({
      id: 'recovery',
      eyebrow: t('quick.card.recovery_eyebrow'),
      title: t('recovery.restore'),
      sub: t('quick.card.recovery_sub'),
      tone: 'warn',
      confirmLabel: t('quick.card.restore'),
      run: recoverDesktop
    });
  }

  const others = recentGames(resumeTitle);

  if (resumeTitle) {
    const game = findGameByTitle(resumeTitle);
    const played = game ? playedSeconds(game.id) : 0;
    const progress = game ? achievementsOfGame(game.id) : null;
    const session = state.quickMenu.session;
    const sessionElapsed =
      session && session.start_unix
        ? Math.max(session.elapsed_seconds || 0, Math.floor(Date.now() / 1000) - session.start_unix)
        : 0;
    const meta = [
      sessionElapsed >= 60 && t('quick.card.in_game_since', { time: formatPlayed(sessionElapsed) }),
      played >= 60 && t('quick.card.played_total', { time: formatPlayed(played) })
    ]
      .filter(Boolean)
      .join(' · ');
    cards.push({
      id: 'resume',
      eyebrow: t('quick.card.running_eyebrow'),
      title: resumeTitle,
      sub: meta || t('quick.card.game_started'),
      art: artOf(game),
      confirmLabel: t('quick.card.resume'),
      toGame: true,
      run: resumeGame
    });
    if (progress && progress.total > progress.unlocked) {
      const nextList =
        state.quickMenu.nextAchievements && state.quickMenu.nextAchievements.gameKey === progress.key
          ? state.quickMenu.nextAchievements.list
          : null;
      const topNext =
        nextList && nextList.length
          ? nextList
              .slice(0, 3)
              .map((a) => (a.rarity ? `${a.title} (${Math.round(a.rarity)}\u00a0%)` : a.title))
              .join(' · ')
          : t('quick.card.achievements_remaining', { remaining: progress.total - progress.unlocked, total: progress.total });
      cards.push({
        id: 'next-achievements',
        eyebrow: t('quick.card.next_achievements_eyebrow', { unlocked: progress.unlocked, total: progress.total }),
        title: nextList && nextList.length ? nextList[0].title : t('quick.card.achievements_to_unlock'),
        sub: nextList && nextList.length > 1 ? topNext : nextList && nextList.length ? nextList[0].description || topNext : topNext,
        progress: Math.round((progress.unlocked * 100) / progress.total),
        confirmLabel: t('quick.card.see_achievements'),
        run: () => {
          document.body.classList.add('settings-open');
          openAchievements(progress);
          state.settings.back = null;
        }
      });
    }
  }

  // Hors jeu : la dernière partie d'abord, puis ce qui demande quelque chose
  if (!resumeTitle && others.length) {
    const [game] = others;
    const played = playedSeconds(game.id);
    cards.push({
      id: 'continue',
      eyebrow: t('home.row.continue'),
      title: game.title,
      sub: [capitalize(formatWhen(lastPlayed(game))), played >= 60 && t('home.played_time', { time: formatPlayed(played) })]
        .filter(Boolean)
        .join(' · '),
      art: artOf(game),
      confirmLabel: t('hero.play'),
      run: () => launchGame(game)
    });
  }

  const pad = state.padBattery;
  if (isLowBattery(pad)) {
    cards.push({
      id: 'pad-low',
      eyebrow: t('quick.pad'),
      title: t('quick.battery', { value: batteryText(pad!) }),
      sub: t('padhelp.battery_low_title'),
      art: '/assets/notifications/pad-battery-card.svg',
      tone: 'warn',
      keepOpen: true,
      confirmLabel: t('quick.card.see'),
      run: () => showQuickPage('pad')
    });
  }

  if (!isTv && !resumeTitle && !isNoTvMode()) cards.push(displayCard(isTv));

  if (state.appUpdate && state.appUpdate.state === 'ready') {
    cards.push({
      id: 'app-update',
      eyebrow: t('quick.card.app_update_eyebrow'),
      title: t('quick.card.app_update_title', { version: state.appUpdate.version || '' }).trim(),
      sub: t('quick.card.app_update_sub'),
      confirmLabel: t('quick.card.restart'),
      run: installAppUpdate
    });
  }

  if (state.music.now) {
    const { now } = state.music;
    const sourceName = now.app_name || t('quick.music');
    const dur = now.duration_ms || 0;
    const pct = dur > 0 ? Math.min(100, Math.round(((now.position_ms || 0) * 100) / dur)) : null;
    cards.push({
      id: 'music',
      eyebrow: now.playing
        ? t('quick.card.music_playing_eyebrow', { source: sourceName })
        : t('quick.card.music_paused_eyebrow', { source: sourceName }),
      title: now.title || sourceName,
      sub: [now.artist, now.album].filter(Boolean).join(' · ') || sourceName,
      art: now.art || null,
      musicProgress: pct,
      keepOpen: true,
      confirmLabel: t('quick.card.open_player'),
      run: () => showQuickPage('music')
    });
  }

  if (state.updates.length) {
    const first = state.updates[0];
    cards.push({
      id: 'updates',
      eyebrow: state.updates.some(isUpdating) ? t('quick.card.downloads_eyebrow') : t('quick.card.updates_eyebrow'),
      title: updatesSummary(),
      sub: first ? first.title : t('quick.card.see_queue'),
      progress: first && first.progress != null ? Math.round(first.progress * 100) : null,
      confirmLabel: t('quick.card.see'),
      run: () => openSettings('updates')
    });
  }

  const full = fullDrive();
  if (full) {
    cards.push({
      id: 'disk',
      eyebrow: t('storage.title'),
      title: t('quick.card.disk_full', { drive: full.drive.slice(0, 2) }),
      sub: t('quick.card.disk_free', { size: formatBytes(full.free_bytes) }),
      tone: 'warn',
      confirmLabel: t('quick.card.see'),
      run: () => openSettings('global', null, 'storage')
    });
  }

  const next = resumeTitle ? others : others.slice(1);
  if (next.length) {
    cards.push({
      id: 'switch',
      eyebrow: t('home.row.recent'),
      title: t('quick.card.switch_game'),
      sub: next.map((g) => g.title).join(' · '),
      art: artOf(next[0]),
      keepOpen: true,
      confirmLabel: t('quick.card.see'),
      run: () => showQuickPage('game')
    });
  }

  // En dernier : une alerte passe devant, et « Bureau » reste de toute façon dans la barre
  if (isTv) cards.push(displayCard(isTv));

  if (cards.length < 2) {
    const week = playedThisWeek();
    const gamesCount = (state.achievements && state.achievements.games && state.achievements.games.length) || 0;
    cards.push({
      id: 'profile',
      eyebrow: t('quick.card.profile_eyebrow'),
      title: state.profile.name || t('quick.card.player_fallback'),
      sub: week >= 60
        ? t('quick.card.played_week', { time: formatPlayed(week) })
        : gamesCount
          ? tCount(gamesCount, 'quick.card.games_with_achievements_one', 'quick.card.games_with_achievements_many')
          : t('quick.card.profile_sub'),
      confirmLabel: t('quick.card.open'),
      run: () => openSettings('profile')
    });
  }

  return cards.slice(0, 3);
}

const SWITCHER_GAMES = 5;

// Les derniers jeux, sauf celui déjà ouvert
function recentGames(running: string | null) {
  return getVisibleGames()
    .filter((g) => lastPlayed(g) > 0 && g.title !== running)
    .sort((a, b) => lastPlayed(b) - lastPlayed(a))
    .slice(0, SWITCHER_GAMES);
}

/** Sans jaquette, l'initiale du jeu prend la même place */
const thumbOf = (game: Game | null, title = game!.title) => ({
  cover: (game && (game.cover_data_url || game.hero_data_url)) || null,
  initial: (title.trim()[0] || '?').toUpperCase()
});

// En choisir un remplace le jeu ouvert, s'il y en a un
function recentGameItems(running: string | null): QuickItem[] {
  return recentGames(running).map((game, i) => ({
      section: i || !running ? null : t('home.row.recent'),
      label: game.title,
      sub: capitalize(formatWhen(lastPlayed(game))),
      ...thumbOf(game),
      confirmLabel: t('hero.play'),
      run: () =>
        running
          ? confirmFromMenu({
              title: t('launch.close_other_title', { title: running }),
              message: t('launch.close_other_message', { title: game.title }),
              confirmLabel: t('launch.close_other_confirm'),
              onConfirm: () => replaceRunningGame(game)
            })
          : launchGame(game)
    }));
}

function getGameSwitcherItems(): QuickItem[] {
  const title = state.quickMenu.resumeTitle;
  if (!title) return recentGameItems(null);
  const { openMedia = [] } = state.quickMenu;
  const others = openMedia.filter((name) => name !== title);
  return [
    {
      label: t('quick.resume_game'),
      sub: title,
      ...thumbOf(findGameByTitle(title), title),
      confirmLabel: t('quick.card.resume'),
      toGame: true,
      run: resumeGame
    },
    ...recentGameItems(title),
    // Loin de Reprendre, et à garder appuyé : un appui de trop ne ferme pas une partie
    ...others.map((name, i) => closeRow(name, true, !i)),
    closeRow(title, openMedia.includes(title), !others.length)
  ];
}

/** `media` : une application du Multimédia, qui dit son nom : il peut y en avoir plusieurs, même derrière un jeu */
function closeRow(title: string, media: boolean, apart: boolean): QuickItem {
  return {
    label: media ? t('header.close_running', { title }) : t('quick.close_game'),
    sub: state.quickMenu.pressedShort ? t('quick.close_hold') : media ? '' : title,
    icon: PS_ICONS.close,
    danger: true,
    apart,
    confirmLabel: t('quick.close_hold'),
    run: () => askToClose(title, confirmFromMenu, false, media),
    held: () => closeGame(title, confirmFromMenu, false, media)
  };
}

function getPopoverItems(page: string): QuickItem[] {
  const isTv = Boolean(state.tvStatus && state.tvStatus.tv_mode_active);
  if (page === 'game') return getGameSwitcherItems();
  if (page === 'power') return getPowerItems(isTv);
  if (page === 'timer') return getTimerItems(redrawMenu);
  if (page === 'night_light') return getNightLightItems();
  if (page === 'music') return getMusicItems();
  if (page === 'sound') return getSoundItems();
  if (page === 'output') return getOutputItems();
  if (page === 'brightness') return getBrightnessItems();
  if (page === 'pad') return getPadItems();
  if (page === 'bluetooth') return getBluetoothItems(() => state.quickMenu.open && renderQuickMenu());
  if (page === 'clips') return getClipItems();
  if (page === 'notifs') return getNotifItems(showQuickPage, redrawMenu);
  return [];
}

function getActiveList(): QuickItem[] {
  const { page, zone } = state.quickMenu;
  if (page !== 'main') return getPopoverItems(page);
  return zone === 'cards' ? (getActivityCards() as (QuickCard & QuickItem)[]) : getDockItems();
}

function getPadItems(): QuickItem[] {
  return [
    {
      label: state.pointer ? t('quick.pad.stop_mouse') : t('quick.pad.start_mouse'),
      sub: t('quick.pad.mouse_sub'),
      run: () => setPointer(!state.pointer)
    },
    // Une manette Xbox, intégrée ou branchée en USB ne s'éteint pas d'ici
    ...(state.pads.some((pad) => pad.can_turn_off)
      ? [{ label: t('quick.pad.turn_off'), sub: t('quick.pad.turn_off_sub', { guide: padLabels(true).guide }), run: turnPadOff }]
      : []),
    { label: t('quick.pad.settings'), sub: t('quick.pad.settings_sub'), run: () => openSettings('global', 'buttons') },
    // Une seule manette : son niveau est déjà sous le titre
    ...(state.pads.length > 1 ? state.pads : []).map((pad) => ({
      label: pad.name,
      sub: pad.battery ? t('quick.battery', { value: batteryText(pad.battery) }) : t('quick.pad.no_level'),
      icon: PS_ICONS.pad,
      keepOpen: true,
      run: () => {}
    }))
  ];
}

async function turnPadOff() {
  try {
    await invokeBackend('pad_turn_off');
  } catch (err) {
    showToast(String(err), true);
  }
}

export function pointerHelpText() {
  const b = padLabels(true);
  return t('quick.pointer_help', { confirm: b.confirm, guide: b.guide.replace(/^./, (c) => c.toUpperCase()) });
}

// Jamais dans un jeu : le mode s'arrête de lui-même quand un jeu ou Vesper passe devant
async function setPointer(on: boolean) {
  try {
    // Afficher la fenêtre qui attend met aussi la souris en marche
    const told = await (on ? invokeBackend('show_launcher') : invokeBackend('set_pointer', { on: false }));
    // Sur Luna et Xbox Cloud Gaming, la souris a d'autres boutons : le moteur les a déjà dits
    if (on && !told) showToast(pointerHelpText(), false, { kind: 'pad' });
  } catch (err) {
    showToast(String(err), true);
  }
}

function getPowerItems(isTv: boolean): QuickItem[] {
  // La veille reste sur la télé, comme une console ; l'arrêt rend le bureau, et la veille aussi depuis un écran virtuel
  const sleepsOnTv = isTv && !state.tvStatus.stream_mode_active;
  const screens = (action: string) =>
    isTv && !(action === 'sleep' && sleepsOnTv) ? t('quick.power.screens_on_prefix') : '';
  const game = state.quickMenu.resumeTitle
    ? t('quick.power.game_open_prefix', { title: state.quickMenu.resumeTitle })
    : '';
  // Rien à perdre, rien à rallumer : pas de question, le compte à rebours suffit pour annuler
  const atOnce = !game && !screens('sleep') && !state.quickMenu.fromDesktopOverlay;
  const power = (action: string, title: string, confirmLabel: string, note = '') => () =>
    confirmFromMenu({
      title,
      message: `${game}${note}${screens(action)}`.trim() || t('quick.power.cancel_hint'),
      confirmLabel,
      onConfirm: () => runPowerAction(action)
    });
  // Le compte à rebours dit lui-même que les écrans du bureau se rallument : la question ne reste que par-dessus un jeu ou le Bureau
  const powerOff = (action: string, title: string, confirmLabel: string) =>
    game || state.quickMenu.fromDesktopOverlay
      ? power(action, title, confirmLabel)
      : () => runPowerAction(action, screens(action).trim());
  const timerRow = powerTimerRow(showQuickPage, redrawMenu);
  return [
    ...(state.powerTimer ? [timerRow] : []),
    {
      label: t('quick.power.sleep'),
      sub: sleepsOnTv ? t('quick.power.sleep_tv_sub') : '',
      run: atOnce ? () => sayGoodNight(() => sendPower('sleep')) : power('sleep', t('quick.power.sleep_title'), t('quick.power.sleep'), game && t('quick.power.sleep_game_note'))
    },
    {
      label: t('quick.power.shutdown'),
      run: powerOff('shut_down', t('quick.power.shutdown_title'), t('quick.power.shutdown_confirm'))
    },
    {
      label: t('quick.power.restart'),
      run: powerOff('restart', t('quick.power.restart_title'), t('quick.power.restart_confirm'))
    },
    ...(state.players.length > 1
      ? [{ label: t('quick.power.switch_player'), sub: t('quick.power.playing_now', { name: state.profile.name }), run: openWho }]
      : []),
    // Pas par-dessus un jeu ni le Bureau : elle prend tout l'écran
    ...(game || state.quickMenu.fromDesktopOverlay
      ? []
      : [
          {
            label: proTag(t('timer.night_light')),
            sub: t('timer.night_light_sub'),
            keepOpen: true,
            run: () => {
              if (!isPro()) {
                closeQuickMenu();
                requirePro();
                return;
              }
              showQuickPage('night_light');
            }
          }
        ]),
    ...(state.powerTimer ? [] : [timerRow]),
    {
      label: t('quick.power.minimize'),
      sub: t('quick.power.minimize_sub'),
      run: minimizeToDesktop
    },
    {
      label: t('quick.power.quit'),
      danger: true,
      run: () =>
        confirmFromMenu({
          title: t('quick.power.quit_title'),
          message: isTv
            ? t('quick.power.quit_tv_msg')
            : state.usingPad
              ? t('quick.power.quit_pad_msg', { guide: padLabels().guide })
              : t('quick.power.quit_bg_msg'),
          confirmLabel: t('quick.power.quit_confirm'),
          onConfirm: quitVesper
        })
    }
  ];
}

export function showQuickPage(page: string | undefined) {
  const qm = state.quickMenu as QuickMenu;
  cancelRowHold();
  qm.pressedShort = false;
  if (page === 'notifs') markLogSeen();
  const dock = getDockItems();
  qm.dockIds = dock.map((item) => item.id);
  if (page === 'main') {
    qm.page = 'main';
    qm.zone = 'dock';
    qm.dockIndex = Math.max(0, Math.min(qm.dockIndex || 0, dock.length - 1));
    qm.index = qm.dockIndex;
  } else {
    const targetDockId = dockPage(page);
    const dockIdx = dock.findIndex((d) => d.pageId === targetDockId || d.id === targetDockId);
    if (dockIdx >= 0) qm.dockIndex = dockIdx;
    qm.page = page!;
    qm.index = page === 'music' && state.music.now ? 1 : 0;
  }
  renderQuickMenu();
  syncMusicProgressTicker();
  if (page === 'music') refreshMusic();
  if (page === 'sound') loadSound();
  if (page === 'bluetooth') loadBluetooth(() => state.quickMenu.open && renderQuickMenu());
  if (page === 'brightness') refreshBrightness().then(() => state.quickMenu.open && renderQuickMenu());
}

async function runPowerAction(action: string, note = '') {
  // Même après la question : on peut encore changer d'avis avant que tout se ferme
  if (action !== 'sleep') {
    sayGoodNight(() => sendPower(action), action, note);
    return;
  }
  setBusy(t('quick.power.sleeping'));
  await sendPower(action);
  setBusy(null);
}

/** Depuis un profil verrouillé. Rien ne le dit d'avance : le compte à rebours prévient qu'un jeu est ouvert */
export function powerOffLocked(action: string, game: string) {
  sayGoodNight(() => sendPower(action), action, game ? t('quick.power.game_open_prefix', { title: game }).trim() : '');
}

/** `false` : le PC ne va ni s'endormir ni s'éteindre */
async function sendPower(action: string) {
  if (!hasTauri) {
    showToast(t('quick.power.simulated'));
    return false;
  }
  try {
    await invokeBackend('power_action', { action });
    if (action === 'sleep') lockAfterSleep(); // la réponse arrive au réveil : l'accueil ne se montre pas entre-temps
    return true;
  } catch (err) {
    showToast(String(err), true);
    return false;
  }
}

// Par-dessus le jeu ou le bureau, annuler ramène au menu et confirmer rend son fond à Vesper
function confirmFromMenu(options: ConfirmOptions & { onConfirm: () => unknown }) {
  const { resumeTitle, fromGame, fromDesktopOverlay } = state.quickMenu;
  openConfirmModal({
    ...options,
    onCancel: leadsToGame() || fromDesktopOverlay
      ? () => {
          openQuickMenu(resumeTitle);
          state.quickMenu.fromGame = fromGame;
          state.quickMenu.fromDesktopOverlay = fromDesktopOverlay;
          renderQuickMenu();
        }
      : null,
    onConfirm: () => {
      setOverGame(false);
      return options.onConfirm();
    }
  });
}

/* Garder ✕ appuyé sur une ligne qui le demande : la jauge du cadre se remplit, puis l'action part */

let rowHold: ReturnType<typeof setTimeout> | null = null;

function cancelRowHold() {
  if (!rowHold) return;
  clearTimeout(rowHold);
  rowHold = null;
  for (const type of ['keyup', 'blur']) window.removeEventListener(type, letGo);
  const ring = document.getElementById('cursor');
  if (ring) ring.classList.remove('holding', 'on-row');
}

const letGo = (e: Event) => {
  if (e.type === 'blur') cancelRowHold();
  else if ((e as KeyboardEvent).key === 'Enter' || (e as KeyboardEvent).key === ' ') releaseRowHold();
};

function startRowHold(item: QuickItem) {
  claimFeedback();
  if (rowHold) return; // la touche se répète tant qu'elle est tenue
  rowHold = setTimeout(() => {
    cancelRowHold();
    feedback('confirm');
    closeQuickMenu();
    setOverGame(false);
    item.held?.();
  }, HOLD_MS);
  for (const type of ['keyup', 'blur']) window.addEventListener(type, letGo);
  const ring = document.getElementById('cursor');
  if (ring) ring.classList.add('holding', 'on-row');
  feedback('press');
}

/** Lâché trop tôt : rien n'est fait, la ligne dit quoi faire */
export function releaseRowHold() {
  if (!rowHold) return;
  cancelRowHold();
  state.quickMenu.pressedShort = true;
  sayDone(t('quick.close_hold'));
  feedback('limit');
  renderQuickMenu();
}

export async function recoverDesktop() {
  if (!hasTauri || state.busyMessage) return;
  setBusy(t('quick.recover.busy'));
  try {
    state.tvStatus = (await invokeBackend('restore_desktop_now'))!;
    state.zone = 'cards';
    renderStage();
    showToast(t('quick.recover.done'), false, { kind: 'tv' });
  } catch (err) {
    showToast(String(err), true);
  } finally {
    setBusy(null);
  }
}

let sessionTicker: ReturnType<typeof setTimeout> | null = null;

function loadNextAchievementsFor(title: string, menu: QuickMenuState) {
  const game = findGameByTitle(title);
  const progress = game ? achievementsOfGame(game.id) : null;
  if (!progress || isPlatinumProgress(progress)) return;
  if (menu.nextAchievements && menu.nextAchievements.gameKey === progress.key) return;
  nextAchievements(progress.key).then((list) => {
    if (state.quickMenu !== menu || !menu.open || !list.length) return;
    menu.nextAchievements = { gameKey: progress.key, list };
    renderQuickMenu();
  });
}

export async function openQuickMenu(title: string | null = null) {
  finishDockEdit();
  state.quickMenu = {
    open: true,
    page: 'main',
    zone: 'dock',
    index: 0,
    dockIndex: 0,
    cardIndex: 0,
    resumeTitle: title,
    fromGame: false,
    fromDesktopOverlay: false,
    volume: null,
    session: null,
    nextAchievements: null,
    drives: null,
    edit: null
  };
  delete document.getElementById('quickMenuItems')!.dataset.view;
  renderQuickMenu();
  document.getElementById('quickMenu')!.classList.add('open');
  syncAmbienceVeil();
  clearInterval(sessionTicker!);
  sessionTicker = setInterval(() => {
    if (state.quickMenu.open && state.quickMenu.page === 'main' && state.quickMenu.session) {
      renderQuickMenu();
    }
  }, 15000);
  if (sessionTicker && typeof sessionTicker.unref === 'function') sessionTicker.unref();
  if (!hasTauri) return;
  const menu = state.quickMenu;
  let queued = false;
  // Plusieurs réponses arrivent ensemble : un seul dessin suffit
  const redrawSoon = () => {
    if (queued) return;
    queued = true;
    Promise.resolve().then(() => {
      queued = false;
      if (state.quickMenu === menu && menu.open) renderQuickMenu();
    });
  };
  if (title) loadNextAchievementsFor(title, menu);
  refreshBattery().then(redrawSoon);
  refreshSystemBattery().then(redrawSoon);
  refreshBrightness().then(redrawSoon);
  refreshMusic();
  // Chaque réponse arrive quand elle peut, sans déplacer un choix déjà fait
  const fill = async <K extends CommandWithoutArgs>(command: K, apply: (answer: NonNullable<Commands[K]['result']>) => void) => {
    try {
      const answer = await invokeBackend(command);
      if (!answer || state.quickMenu !== menu) return;
      apply(answer);
      redrawSoon();
    } catch (_) {}
  };
  fill('get_volume', (volume) => {
    menu.volume = volume;
  });
  fill('active_session_info', (session) => {
    menu.session = session;
  });
  fill('drive_space', (drives) => {
    menu.drives = drives;
  });
  fill('game_screen_rate', (hz) => {
    showToast(t('quick.game_screen_rate', { hz }), true, { kind: 'warning' });
  });
  fill('open_media_apps', (titles) => {
    menu.openMedia = titles;
  });
  fill('resumable_game', (foundTitle) => {
    menu.resumeTitle = foundTitle;
    loadNextAchievementsFor(foundTitle, menu);
  });
}

/** Le PC se réveille : un jeu laissé ouvert se reprend d'un appui. Derrière lui ou l'écran verrouillé, on attend d'être vu */
export async function offerResumeAfterSleep() {
  if (!hasTauri || state.quickMenu.open || state.locked) return;
  if (!document.hasFocus()) {
    window.removeEventListener('focus', offerResumeAfterSleep);
    window.addEventListener('focus', offerResumeAfterSleep, { once: true });
    return;
  }
  const title = await invokeBackend('resumable_game').catch(() => null);
  if (!title || state.quickMenu.open || state.locked || !document.hasFocus()) return;
  openQuickMenu(title);
  const at = getActivityCards().findIndex((card) => card.id === 'resume');
  if (at < 0) return;
  Object.assign(state.quickMenu, { zone: 'cards', cardIndex: at, index: at });
  renderQuickMenu();
}

export function closeQuickMenu() {
  finishDockEdit();
  cancelRowHold();
  state.quickMenu.open = false;
  clearInterval(sessionTicker!);
  sessionTicker = null;
  document.getElementById('quickMenu')!.classList.remove('open');
  syncAmbienceVeil();
  syncMusicProgressTicker();
}

function miniBatteryHtml(battery: PadBattery | null | undefined) {
  if (!battery) return '';
  return `<span class="quick-dock-bat ${isLowBattery(battery) ? 'low' : ''} ${battery.charging ? 'charging' : ''}" aria-hidden="true"><i style="width:${battery.percent}%"></i></span>`;
}

function statusPillHtml() {
  const isTv = Boolean(state.tvStatus && state.tvStatus.tv_mode_active);
  const handheldMode = Boolean(state.globalProfile && state.globalProfile.handheld_mode);
  const bat = state.padBattery;
  const pcBat = state.systemBattery;
  const clockEl = document.getElementById('clock');
  const time =
    (clockEl && clockEl.textContent) || formatTime(new Date());
  const modeLabel = isTv ? t('quick.status.tv') : handheldMode ? t('quick.status.handheld') : t('quick.desk');
  const pcBatHtml =
    pcBat && pcBat.present
      ? `<span class="quick-status-bat ${isLowBattery(pcBat) ? 'low' : ''}"><b aria-hidden="true"><i style="width:${pcBat.percent}%"></i></b><span>PC ${escapeHtml(systemBatteryText(pcBat))}</span></span>`
      : '';
  const batHtml = bat
    ? `<span class="quick-status-bat ${isLowBattery(bat) ? 'low' : ''}"><b aria-hidden="true"><i style="width:${bat.percent}%"></i></b><span>${escapeHtml(batteryText(bat))}</span></span>`
    : '';
  return `
    <span class="quick-status-mode ${isTv ? 'is-tv' : ''}"><i></i>${escapeHtml(modeLabel)}${state.night ? escapeHtml(t('quick.status.night_suffix')) : ''}</span>
    ${pcBatHtml}
    ${batHtml}
    <span class="quick-status-time mono">${escapeHtml(time)}</span>
  `;
}

function popoverSubtitle(page: string) {
  const { resumeTitle, sound } = state.quickMenu;
  if (page === 'game') return resumeTitle || '';
  if (page === 'sound') {
    const current = sound && sound.outputs && sound.outputs.find((o) => o.current);
    return current ? current.name : t('quick.sound_sub');
  }
  if (page === 'output') return t('quick.output_sub');
  if (page === 'brightness') return state.brightness && state.brightness.supported ? t('quick.brightness_current', { percent: state.brightness.percent }) : t('quick.screen');
  if (page === 'pad') return state.padBattery ? t('quick.battery', { value: batteryText(state.padBattery) }) : t('quick.pad_sub');
  if (page === 'bluetooth') return bluetoothSummary();
  if (page === 'clips') return state.globalProfile.clips_enabled ? t('quick.clips_memory', { length: clipLength() }) : t('quick.clips_sub');
  if (page === 'notifs') return notifSubtitle();
  return '';
}

function renderPopoverRowHtml(item: QuickItem, idx: number, focused: boolean) {
  const hasSlider = item.level !== undefined;
  const cls = [
    'quick-row',
    focused ? 'focused-row' : '',
    item.danger ? 'is-danger' : '',
    item.apart ? 'is-apart' : '',
    hasSlider ? 'has-slider' : ''
  ]
    .filter(Boolean)
    .join(' ');
  const icon = item.cover
    ? `<img class="quick-row-cover" src="${escapeHtml(item.cover)}" alt="" decoding="async" />`
    : item.initial
      ? `<span class="quick-row-cover quick-row-initial" aria-hidden="true">${escapeHtml(item.initial)}</span>`
      : item.icon
        ? `<span class="quick-row-icon ${item.iconClass || ''}">${item.icon}</span>`
        : '';
  const label = `<span class="quick-row-label">${escapeHtml(item.label)}</span>`;
  const section = item.section ? `<p class="quick-row-section">${escapeHtml(item.section)}</p>` : '';
  const slider = hasSlider
    ? `<div class="quick-slider" data-quick-slider="${idx}"><div class="quick-slider-track"><i style="width:${item.level}%"></i></div></div>`
    : '';
  return `${section}
    <button type="button" class="${cls}" data-quick="${idx}">
      <div class="quick-row-head">
        ${icon}
        ${item.note ? `<span class="quick-row-text">${label}<span class="quick-row-note">${escapeHtml(item.note)}</span></span>` : label}
        <small class="quick-row-sub">${escapeHtml(item.sub || '')}</small>
      </div>
      ${slider}
    </button>`;
}

export function renderQuickMenu() {
  const qm = state.quickMenu as QuickMenu;
  const allIcons = allDockItems();
  const dock = arrangedDock(allIcons);
  const cards = getActivityCards();
  const isMain = qm.page === 'main';
  const isMusic = qm.page === 'music';

  // Une réponse tardive peut ajouter une icône : on tient toujours la même. Sans choix fait, la première de la barre
  const heldId = qm.edit ? qm.edit.id : qm.dockIndex > 0 && qm.dockIds && qm.dockIds[qm.dockIndex];
  const heldAt = heldId ? dock.findIndex((item) => item.id === heldId) : -1;
  if (heldAt >= 0) {
    qm.dockIndex = heldAt;
    if (isMain && qm.zone === 'dock') qm.index = heldAt;
  }
  qm.dockIndex = Math.max(0, Math.min(qm.dockIndex || 0, dock.length - 1));
  if (qm.edit) qm.edit.id = dock[qm.dockIndex].id;
  qm.dockIds = dock.map((item) => item.id);
  qm.canShowAll = Boolean(qm.showAll) || dock.length < allIcons.length;
  qm.cardIndex = Math.max(0, Math.min(qm.cardIndex || 0, Math.max(0, cards.length - 1)));

  const activeList = getActiveList();
  if (activeList.length) {
    qm.index = Math.max(0, Math.min(qm.index, activeList.length - 1));
  } else {
    qm.index = 0;
  }
  if (isMain) {
    if (qm.zone === 'cards' && cards.length) qm.cardIndex = qm.index;
    else {
      qm.zone = 'dock';
      qm.dockIndex = qm.index;
    }
  }

  const statusEl = document.getElementById('quickMenuStatus');
  if (statusEl) patchHtml(statusEl, statusPillHtml());

  const surface = document.getElementById('quickMenuSurface');
  const topEl = document.getElementById('quickMenuTop');
  const itemsEl = document.getElementById('quickMenuItems');

  if (surface) {
    surface.classList.toggle('is-popover', !isMain);
    surface.classList.toggle('is-cards', isMain);
    surface.classList.toggle('quick-music', isMusic);
    const art = isMusic && state.music.now && state.music.now.art ? safeCssUrl(state.music.now.art) : 'none';
    surface.style.setProperty('--music-art', art);
  }

  // Une autre page est un autre contenu, et arrive avec son animation
  const view = qm.edit ? 'edit' : qm.page;
  if (itemsEl!.dataset.view !== view) {
    itemsEl!.dataset.view = view;
    itemsEl!.innerHTML = '';
  }

  if (qm.edit) {
    topEl!.innerHTML = '';
    itemsEl!.className = 'dock-edit';
    patchHtml(itemsEl!, dockEditHtml(qm.edit.id));
  } else if (isMain) {
    topEl!.innerHTML = '';
    itemsEl!.className = 'quick-cards';
    const cardsHtml = cards
      .map((card, idx) => {
        const focused = qm.zone === 'cards' && qm.index === idx;
        const bg = card.art ? ` style="--card-art:${escapeHtml(safeCssUrl(card.art))}"` : '';
        const bar =
          card.musicProgress != null
            ? `<span class="quick-card-bar"><i data-music-fill style="width:${card.musicProgress}%"></i></span>`
            : card.progress != null
              ? `<span class="quick-card-bar"><i style="width:${card.progress}%"></i></span>`
              : '';
        const cls = [
          'quick-card',
          focused ? 'focused-row' : '',
          card.art ? 'has-art' : '',
          card.tone ? `tone-${card.tone}` : ''
        ]
          .filter(Boolean)
          .join(' ');
        return `<button type="button" class="${cls}" data-quick-card="${idx}"${bg}>
          <span class="quick-card-eyebrow">${escapeHtml(card.eyebrow)}</span>
          <strong class="quick-card-title">${escapeHtml(card.title)}</strong>
          <small class="quick-card-sub">${escapeHtml(card.sub || '')}</small>
          ${bar}
        </button>`;
      })
      .join('');
    patchHtml(itemsEl!, cardsHtml);
  } else {
    const meta = POPOVER_META[qm.page] || { titleKey: 'quick.menu', icon: '' };
    const sub = popoverSubtitle(qm.page);
    const topHtml = `
      <div class="quick-pop-head">
        <span class="quick-pop-icon">${meta.icon}</span>
        <div>
          <strong class="quick-pop-title">${escapeHtml(t(meta.titleKey))}</strong>
          ${sub ? `<span class="quick-pop-sub">${escapeHtml(sub)}</span>` : ''}
        </div>
      </div>
      ${isMusic ? nowPlayingHtml() : ''}
    `;
    patchHtml(topEl!, topHtml);

    itemsEl!.className = 'quick-pop-list';
    if (isMusic && state.music.now) {
      const transportHtml = activeList
        .map((item, idx) => {
          if (!item.transport) return '';
          const cls = [
            'quick-transport-btn',
            idx === qm.index ? 'focused-row' : '',
            item.primary ? 'is-primary' : ''
          ]
            .filter(Boolean)
            .join(' ');
          return `<button type="button" class="${cls}" data-quick="${idx}" aria-label="${escapeHtml(item.label)}">${item.icon || ''}</button>`;
        })
        .join('');
      const restHtml = activeList
        .map((item, idx) => (item.transport ? '' : renderPopoverRowHtml(item, idx, idx === qm.index)))
        .join('');
      patchHtml(itemsEl!, `<div class="quick-transport-row">${transportHtml}</div>${restHtml}`);
    } else {
      patchHtml(itemsEl!, activeList.map((item, idx) => renderPopoverRowHtml(item, idx, idx === qm.index)).join(''));
    }
    showFocusedRow();
  }

  const dockEl = document.getElementById('quickMenuDock');
  const openDockTarget = dockPage(qm.page);
  if (dockEl) {
    dockEl.classList.toggle('is-editing', Boolean(qm.edit));
    const dockHtml = dock
      .map((item, idx) => {
        const focused = isMain && qm.zone === 'dock' && qm.index === idx;
        const active = !isMain && (item.pageId === openDockTarget || item.id === openDockTarget);
        const cls = [
          'quick-dock-btn',
          focused ? 'focused-row' : '',
          active ? 'is-active' : '',
          item.danger ? 'is-danger' : '',
          item.avatar ? 'is-avatar' : '',
          qm.edit && isDockHidden(item.id) ? 'is-hidden' : ''
        ]
          .filter(Boolean)
          .join(' ');
        const inner = item.avatar
          ? `<span class="quick-dock-avatar" style="background:${safeColor(state.profile.color)}">${avatarHtml()}</span>`
          : `<span class="quick-dock-icon">${item.icon}</span>`;
        const dot = item.activeDot ? '<span class="quick-dock-dot" aria-hidden="true"></span>' : '';
        const badge = item.badge ? `<span class="quick-dock-badge mono">${escapeHtml(item.badge)}</span>` : '';
        const news = item.hasNews ? '<span class="quick-dock-news" aria-hidden="true"></span>' : '';
        const bat = miniBatteryHtml(item.battery);
        return `<button type="button" class="${cls}" data-quick-dock="${idx}" data-dock-id="${item.id}" aria-label="${escapeHtml(item.label)}" title="${escapeHtml(item.label)}">${inner}${bat}${dot}${news}${badge}</button>`;
      })
      .join('');
    patchHtml(dockEl, dockHtml);
  }

  const current = activeList[qm.index];
  const hintsEl = document.getElementById('quickMenuHints');
  const hints = hintsHtml(current);
  if (hintsEl && hintsEl.dataset.shown !== hints) {
    hintsEl.dataset.shown = hints;
    hintsEl.innerHTML = hints;
    refreshGlyphs();
  } else if (qm.edit) {
    refreshGlyphs();
  }

  renderCaption(dock, cards);
  syncMusicProgressTicker();
}

function hintsHtml(current: Partial<QuickItem> | undefined) {
  const { page, zone, edit, canShowAll, showAll } = state.quickMenu as QuickMenu;
  // Valider, annuler et masquer sont déjà des boutons, au-dessus de la barre
  if (edit) return padHintsHtml([['dpad', t('dock.move')], ['lb rb', t('dock.pick')]]);
  const isMain = page === 'main';
  return padHintsHtml([
    ...(!isMain ? [['lb rb', t('quick.hint.drawers')]] : []),
    ...(isMain && zone === 'dock' ? [['north', t('dock.arrange')]] : []),
    ...(isMain && zone === 'dock' && canShowAll ? [['west', t(showAll ? 'dock.show_less' : 'dock.show_all')]] : []),
    ...(page === 'notifs' && readLog().list.length ? [['north', t('notifs.clear')]] : []),
    ...(current && current.adjust ? [['dpad', t('quick.hint.adjust')]] : []),
    ...(current && current.inert ? [] : [['confirm', (current && current.confirmLabel) || t('settings.choose')]]),
    ['cancel', !isMain ? t('settings.back') : leadsToGame() ? t('quick.hint.back_to_game') : t('common.close')]
  ]);
}

/** Le nom de ce qui est choisi, sous son icône */
function renderCaption(dock: DockItem[], cards: QuickCard[]) {
  const qm = state.quickMenu;
  const caption = document.getElementById('quickMenuCaption');
  const lines = (title: string, sub: string | null | undefined) => `<strong>${escapeHtml(title)}</strong>${sub ? `<span>${escapeHtml(sub)}</span>` : ''}`;
  const card = cards[qm.index];
  const icon = dock[qm.index];
  if (qm.page !== 'main') caption!.innerHTML = ''; // la page ouverte porte déjà son nom
  else if (qm.zone === 'cards') caption!.innerHTML = card ? lines(card.title, card.eyebrow) : '';
  else caption!.innerHTML = icon ? lines(icon.label, qm.edit ? dockEditNote(icon.id) : icon.sub) : '';

  const under = document.querySelector<HTMLElement>('#quickMenuDock .focused-row');
  caption!.style.translate = 'none';
  if (!under) return;
  const at = boxOf(under);
  const text = boxOf(caption!);
  // En bout de barre, il s'arrête avant l'aide des boutons
  const room = boxOf(document.getElementById('quickMenuHints')!.firstElementChild as HTMLElement).left - at.width / 3 - text.right;
  caption!.style.translate = `${Math.round(Math.min(at.left + at.width / 2 - text.left - text.width / 2, room))}px`;
}

function updateQuickMenuMeta(dock: DockItem[], cards: QuickCard[], activeList: (QuickItem | QuickCard)[]) {
  const qm = state.quickMenu;
  const current = activeList[qm.index];
  const hintsEl = document.getElementById('quickMenuHints');
  const hints = hintsHtml(current);
  if (hintsEl && hintsEl.dataset.shown !== hints) {
    hintsEl.dataset.shown = hints;
    hintsEl.innerHTML = hints;
    refreshGlyphs();
  }
  renderCaption(dock, cards);
}

// Une longue liste défile avec le choix
function showFocusedRow() {
  const row = document.querySelector<HTMLElement>('#quickMenuItems .focused-row');
  if (row) row.scrollIntoView({ block: 'nearest' });
}

// Déplacement léger : met à jour le focus en place sans reconstruire le DOM ni casser les transitions CSS
function updateQuickMenuFocus() {
  const qm = state.quickMenu;
  const dock = getDockItems();
  const cards = getActivityCards();
  const activeList = getActiveList();
  const isMain = qm.page === 'main';

  if (isMain) {
    document.querySelectorAll<HTMLElement>('#quickMenuDock [data-quick-dock]').forEach((btn, idx) => {
      btn.classList.toggle('focused-row', qm.zone === 'dock' && qm.index === idx);
    });
    document.querySelectorAll<HTMLElement>('#quickMenuItems [data-quick-card]').forEach((btn, idx) => {
      btn.classList.toggle('focused-row', qm.zone === 'cards' && qm.index === idx);
    });
  } else {
    document.querySelectorAll<HTMLElement>('#quickMenuItems [data-quick]').forEach((btn) => {
      btn.classList.toggle('focused-row', Number(btn.getAttribute('data-quick')) === qm.index);
    });
    showFocusedRow();
  }
  updateQuickMenuMeta(dock, cards, activeList);
}

/** Un bouton de la manette, ou sa touche au clavier */
export function quickMenuAction(action: string) {
  const qm = state.quickMenu as QuickMenu;
  if (action !== 'confirm') cancelRowHold();
  if (qm.edit) dockEditAction(action);
  else if (action === 'cancel') quickMenuBack();
  else if (action === 'lb' || action === 'rb') quickMenuCyclePopover(action === 'rb' ? 1 : -1);
  else if (['left', 'right', 'up', 'down'].includes(action)) quickMenuDirection(action);
  else if (action === 'confirm') {
    const item = getActiveList()[qm.index];
    if (item && item.held) startRowHold(item);
    else runQuickItem(qm.index);
  } else if (qm.page === 'notifs' && action === 'north' && readLog().list.length) {
    clearNotifs();
    qm.index = 0;
    claimFeedback();
    feedback('back');
    renderQuickMenu();
  } else if (qm.page !== 'main' || qm.zone !== 'dock') return;
  else if (action === 'north') startDockEdit();
  else if (action === 'west' && qm.canShowAll) toggleShowAll();
}

/** Les icônes mises de côté rejoignent la barre, le temps que le menu reste ouvert */
function toggleShowAll() {
  const qm = state.quickMenu as QuickMenu;
  const { id } = getDockItems()[qm.dockIndex];
  slideDock(() => {
    qm.showAll = !qm.showAll;
    qm.dockIds = null;
    qm.index = qm.dockIndex = Math.max(0, getDockItems().findIndex((item) => item.id === id));
  });
}

/* Ranger la barre */

export function startDockEdit() {
  const qm = state.quickMenu as QuickMenu;
  const held = getDockItems()[qm.dockIndex];
  Object.assign(qm, { page: 'main', zone: 'dock', showAll: false, edit: { id: held.id, layout: structuredClone(state.layout) } });
  renderQuickMenu();
}

/** Sans rien à l'écran : sert aussi quand le menu se ferme pendant le rangement */
function finishDockEdit(keep = true) {
  const qm = state.quickMenu as QuickMenu;
  const { edit } = qm;
  if (!edit) return;
  if (!keep) state.layout = edit.layout;
  else if (JSON.stringify(edit.layout) !== JSON.stringify(state.layout)) saveLayout();
  qm.edit = null;
  qm.dockIds = null;
}

function dockEditAction(action: string | undefined) {
  const qm = state.quickMenu;
  const dock = getDockItems();
  const { id } = qm.edit!;
  const at = dock.findIndex((item) => item.id === id);
  const delta = { left: -1, lb: -1, right: 1, rb: 1 }[action!];
  if (delta) {
    const next = dock[at + delta];
    if (!next) return;
    if (action === 'lb' || action === 'rb') qm.edit!.id = next.id;
    else return slideDock(() => moveDockIcon(id, next.id, delta));
  } else if (action === 'west') toggleDockIcon(id);
  else if (action === 'north') return slideDock(resetDock);
  else if (action === 'confirm' || action === 'cancel') {
    finishDockEdit(action === 'confirm');
    // Masquée ou remise à sa place : on reste sur elle si elle est encore là
    const now = getDockItems().findIndex((item) => item.id === id);
    qm.index = qm.dockIndex = now >= 0 ? now : at;
  } else return;
  renderQuickMenu();
}

/** Les icônes qui changent de place glissent vers la nouvelle */
function slideDock(change: () => unknown) {
  const buttons = () => [...document.querySelectorAll<HTMLElement>('#quickMenuDock [data-dock-id]')];
  const before = new Map(buttons().map((el) => [el.dataset.dockId, el.offsetLeft]));
  change();
  renderQuickMenu();
  if (prefersReducedMotion()) return;
  for (const el of buttons()) {
    const prev = before.get(el.dataset.dockId);
    if (prev == null) continue;
    const gap = prev - el.offsetLeft;
    if (gap) el.animate([{ translate: `${gap}px` }, { translate: '0px' }], { duration: 180, easing: 'cubic-bezier(0.22, 1, 0.36, 1)' });
  }
}

// Directions dans le Centre de contrôle, à la manette comme au clavier
function quickMenuDirection(direction: string) {
  const qm = state.quickMenu;

  if (qm.page === 'main') {
    const cards = getActivityCards();
    const dock = getDockItems();
    if (qm.zone === 'dock') {
      if (direction === 'left' || direction === 'right') {
        const delta = direction === 'left' ? -1 : 1;
        qm.dockIndex = loopStep(qm.dockIndex, delta, dock.length);
        qm.index = qm.dockIndex;
        updateQuickMenuFocus();
      } else if (direction === 'up' && cards.length) {
        qm.zone = 'cards';
        qm.cardIndex = Math.max(0, Math.min(qm.cardIndex || 0, cards.length - 1));
        qm.index = qm.cardIndex;
        updateQuickMenuFocus();
      }
      return;
    }
    // zone === 'cards'
    if (direction === 'left' || direction === 'right') {
      const delta = direction === 'left' ? -1 : 1;
      qm.cardIndex = loopStep(qm.cardIndex, delta, cards.length);
      qm.index = qm.cardIndex;
      updateQuickMenuFocus();
    } else if (direction === 'down') {
      qm.zone = 'dock';
      qm.index = Math.max(0, Math.min(qm.dockIndex || 0, dock.length - 1));
      updateQuickMenuFocus();
    }
    return;
  }

  const items = getPopoverItems(qm.page);
  if (!items.length) return;
  const item = items[qm.index];

  // Lecteur Musique : 3 boutons horizontaux (0..2) puis lignes verticales (3+)
  if (qm.page === 'music' && state.music.now) {
    const transportCount = items.filter((i) => i.transport).length;
    if (qm.index < transportCount) {
      if (direction === 'left' || direction === 'right') {
        const delta = direction === 'left' ? -1 : 1;
        qm.index = loopStep(qm.index, delta, transportCount);
        updateQuickMenuFocus();
      } else if (direction === 'down' && items.length > transportCount) {
        qm.index = transportCount;
        updateQuickMenuFocus();
      }
      return;
    }
    if ((direction === 'left' || direction === 'right') && item && item.adjust) {
      item.adjust(direction === 'right' ? 1 : -1);
      return;
    }
    if (direction === 'up') {
      qm.index = qm.index === transportCount ? Math.min(1, transportCount - 1) : qm.index - 1;
      updateQuickMenuFocus();
    } else if (direction === 'down' && qm.index < items.length - 1) {
      qm.index += 1;
      updateQuickMenuFocus();
    }
    return;
  }

  // Sous-menus verticaux : Haut/Bas navigue, Gauche/Droite ajuste les curseurs (Son)
  if ((direction === 'left' || direction === 'right') && item && item.adjust) {
    item.adjust(direction === 'right' ? 1 : -1);
    return;
  }
  if (direction === 'up' || direction === 'down') {
    const delta = direction === 'up' ? -1 : 1;
    qm.index = loopStep(qm.index, delta, items.length);
    updateQuickMenuFocus();
  }
}

// L1 / R1 dans un tiroir : glisser directement au tiroir suivant ou précédent du dock
function quickMenuCyclePopover(delta: number) {
  const qm = state.quickMenu;
  if (!qm.open || qm.page === 'main') return false;
  const dock = getDockItems();
  const popovers = dock.filter((d) => d.pageId && d.keepOpen);
  if (popovers.length < 2) return false;
  const currentId = dockPage(qm.page);
  const curIdx = popovers.findIndex((d) => d.pageId === currentId);
  const next = popovers[((curIdx >= 0 ? curIdx : 0) + Math.sign(delta) + popovers.length) % popovers.length];
  if (!next || next.pageId === currentId) return false;
  showQuickPage(next.pageId);
  return true;
}

function quickMenuBack() {
  const { page } = state.quickMenu;
  if (page === 'main') dismissQuickMenu();
  else showQuickPage(PARENT_PAGE[page] || 'main');
}

function runQuickItem(index: number) {
  const list = getActiveList();
  const item = list[index];
  if (!item) return;
  if (item.inert) {
    claimFeedback();
    feedback('limit');
    return;
  }
  if (item.keepOpen) state.quickMenu.index = index;
  runAndClose(item);
}

// Une action ferme le menu. Par-dessus le jeu, seules celles qui y ramènent gardent le jeu visible
function runAndClose(item: QuickItem | QuickCard) {
  if (!item.keepOpen) closeQuickMenu();
  const done = item.run!();
  if (!state.overGame || state.quickMenu.open || state.confirmModal.open) return;
  if (item.toGame) keepOverGameUntil(done);
  else setOverGame(false);
}

// Menu ouvert depuis le jeu, même si celui-ci s'est réduit derrière (plein écran exclusif)
function leadsToGame() {
  const { fromGame, resumeTitle, fromDesktopOverlay } = state.quickMenu;
  if (fromDesktopOverlay) return Boolean(fromGame && resumeTitle);
  return state.overGame || Boolean(fromGame && resumeTitle);
}

// Fermer le menu sans rien choisir : retour au bureau ou au jeu si on en vient
function dismissQuickMenu() {
  const desktopOverlay = Boolean(state.quickMenu.fromDesktopOverlay);
  const resume = leadsToGame();
  closeQuickMenu();
  if (desktopOverlay) keepOverGameUntil(dismissDesktopOverlay());
  else if (resume) keepOverGameUntil(resumeGame());
}

let sliderDrag: { slider: HTMLElement; idx: number; lastSent: number } | null = null;

function applySliderAtClientX(slider: HTMLElement, idx: number, clientX: number) {
  const item = getPopoverItems(state.quickMenu.page)[idx];
  if (!item || (!item.setPercent && !item.adjust)) return;
  state.quickMenu.index = idx;
  const rect = slider.getBoundingClientRect();
  if (item.setPercent && rect.width > 0) {
    const ratio = Math.max(0, Math.min(1, (clientX - rect.left) / rect.width));
    const pct = Math.round(ratio * 100);
    const fill = slider.querySelector<HTMLElement>('.quick-slider-track i');
    if (fill) fill.style.width = `${pct}%`;
    item.setPercent(pct);
  } else if (item.adjust) {
    const delta = clientX - rect.left < rect.width / 2 ? -1 : 1;
    item.adjust(delta);
  }
}

export function handleQuickMenuPointerDown(e: PointerEvent) {
  const slider = (e.target as HTMLElement).closest<HTMLElement>('[data-quick-slider]');
  if (!slider) return;
  const idx = Number(slider.getAttribute('data-quick-slider'));
  e.preventDefault();
  sliderDrag = { slider, idx, lastSent: 0 };
  applySliderAtClientX(slider, idx, e.clientX);

  const onMove = (ev: PointerEvent) => {
    if (!sliderDrag) return;
    const now = Date.now();
    if (now - sliderDrag.lastSent < 45) return;
    sliderDrag.lastSent = now;
    const liveSlider = document.querySelector<HTMLElement>(`#quickMenu [data-quick-slider="${sliderDrag.idx}"]`) || sliderDrag.slider;
    applySliderAtClientX(liveSlider, sliderDrag.idx, ev.clientX);
  };
  // Interrompu (`pointercancel`), le geste n'a plus de position : elle vaut 0, et le curseur tomberait au minimum
  const onEnd = (ev: PointerEvent) => {
    if (sliderDrag && ev.type === 'pointerup') {
      const liveSlider = document.querySelector<HTMLElement>(`#quickMenu [data-quick-slider="${sliderDrag.idx}"]`) || sliderDrag.slider;
      applySliderAtClientX(liveSlider, sliderDrag.idx, ev.clientX);
    }
    sliderDrag = null;
    window.removeEventListener('pointermove', onMove);
    window.removeEventListener('pointerup', onEnd);
    window.removeEventListener('pointercancel', onEnd);
  };
  window.addEventListener('pointermove', onMove);
  window.addEventListener('pointerup', onEnd);
  window.addEventListener('pointercancel', onEnd);
}

export function handleQuickMenuClick(e: MouseEvent) {
  if (state.quickMenu.edit) {
    const button = (e.target as HTMLElement).closest<HTMLElement>('[data-dock-edit]');
    const icon = (e.target as HTMLElement).closest<HTMLElement>('[data-dock-id]');
    if (button) withFeedback(button.dataset.dockEdit, () => dockEditAction(button.dataset.dockEdit));
    else if (icon) {
      state.quickMenu.edit.id = icon.dataset.dockId!;
      renderQuickMenu();
    }
    return;
  }

  const slider = (e.target as HTMLElement).closest<HTMLElement>('[data-quick-slider]');
  if (slider) {
    const idx = Number(slider.getAttribute('data-quick-slider'));
    applySliderAtClientX(slider, idx, e.clientX);
    return;
  }

  const popItem = (e.target as HTMLElement).closest<HTMLElement>('[data-quick]');
  if (popItem) {
    runQuickItem(Number(popItem.getAttribute('data-quick')));
    return;
  }

  const cardBtn = (e.target as HTMLElement).closest<HTMLElement>('[data-quick-card]');
  if (cardBtn) {
    const idx = Number(cardBtn.getAttribute('data-quick-card'));
    const card = getActivityCards()[idx];
    if (!card) return;
    state.quickMenu.zone = 'cards';
    state.quickMenu.cardIndex = idx;
    state.quickMenu.index = idx;
    runAndClose(card);
    return;
  }

  const dockBtn = (e.target as HTMLElement).closest<HTMLElement>('[data-quick-dock]');
  if (dockBtn) {
    const idx = Number(dockBtn.getAttribute('data-quick-dock'));
    const item = getDockItems()[idx];
    if (!item) return;
    // Cliquer sur l'icône déjà ouverte referme son tiroir
    const activeTarget = dockPage(state.quickMenu.page);
    if (state.quickMenu.page !== 'main' && (item.pageId === activeTarget || item.id === activeTarget)) {
      showQuickPage('main');
      return;
    }
    state.quickMenu.dockIndex = idx;
    if (state.quickMenu.page === 'main') {
      state.quickMenu.zone = 'dock';
      state.quickMenu.index = idx;
    }
    runAndClose(item);
    return;
  }

  if (!(e.target as HTMLElement).closest<HTMLElement>('#quickMenuSurface') && !(e.target as HTMLElement).closest<HTMLElement>('#quickMenuDock')) {
    dismissQuickMenu();
  }
}

/** Verrouillé par-dessus un jeu ou le Bureau : on y retourne sans rien ouvrir */
export const returnUnder = (over: GuideEvent) => (over.desktop_overlay ? dismissDesktopOverlay() : resumeGame());

// Bouton PS : ouvre le Centre de contrôle, ou le referme en rendant la main au jeu / bureau
export function toggleQuickMenu(title: string | null = null) {
  if (state.locked) return;
  if (state.quickMenu.open) {
    const desktopOverlay = Boolean(state.quickMenu.fromDesktopOverlay);
    const resume = !desktopOverlay && !leadsToGame() && Boolean(state.quickMenu.resumeTitle);
    dismissQuickMenu();
    if (resume) resumeGame();
    return;
  }
  if (
    state.launchModeModal.open ||
    state.confirmModal.open ||
    state.libraryModal.open ||
    state.setupOpen ||
    state.tour.open
  ) {
    return;
  }
  // Ces écrans passent devant le menu et prendraient ses boutons
  closeYear();
  closeGalaxy();
  closeShop();
  closePadTest();
  closeGesture();
  closeWho();
  closeGifts();
  closePrices();
  closeKeyboard();
  closeSettings();
  openQuickMenu(title);
}

/** PS gardé appuyé : directement le choix du jeu. Garder encore ne referme rien */
export function openSwitcher() {
  if (!state.quickMenu.open) toggleQuickMenu();
  if (!state.quickMenu.open || state.quickMenu.page === 'game') return;
  finishDockEdit();
  if (getGameSwitcherItems().length) showQuickPage('game');
}

// Bouton PS pendant un jeu ou depuis le Bureau. Vesper n'est pas encore à l'écran : il attend que la page soit prête
export function openMenuFromGame(payload: GuideEvent | null | undefined) {
  const { title = null, over_game: overGame = false, desktop_overlay: desktopOverlay = false, page = null } = payload || {};
  closeLaunchScreen();
  setUsingPad(true); // seul le bouton PS ou Guide mène ici
  if (state.quickMenu.open) state.quickMenu.resumeTitle = title;
  else toggleQuickMenu(title);
  if (state.quickMenu.open) {
    state.quickMenu.fromGame = Boolean(title);
    state.quickMenu.fromDesktopOverlay = Boolean(desktopOverlay);
    renderQuickMenu();
    if (page === 'switcher') openSwitcher();
  }
  // Une autre fenêtre de Vesper attend une réponse : elle garde son fond
  setOverGame(overGame && state.quickMenu.open);
}

// Le menu flottant du Bureau a été fermé par perte de focus (clic sur un autre écran / Alt+Tab)
export function closeDesktopOverlayFromBackend() {
  if (state.quickMenu.open && state.quickMenu.fromDesktopOverlay) {
    closeQuickMenu();
  }
  if (state.overGame) setOverGame(false);
}

async function dismissDesktopOverlay() {
  if (!hasTauri) return;
  try {
    await invokeBackend('dismiss_desktop_overlay');
  } catch (_) {}
}

async function resumeGame() {
  try {
    await invokeBackend('resume_game');
  } catch (err) {
    showToast(String(err), true);
  }
}

async function quitVesper() {
  if (!hasTauri) {
    showToast(t('quick.close.simulated'));
    return;
  }
  try {
    await invokeBackend('quit_vesper');
  } catch (err) {
    showToast(String(err), true);
  }
}

// Une notification arrivée pendant que le menu est ouvert y met son point tout de suite
window.addEventListener('vesper-notifs', redrawMenu);

const PREPARE_AFTER_MS = 1500; // l'accueil a fini d'arriver

/** La première ouverture devait tout fabriquer : le menu est dessiné, fermé, une fois l'accueil au repos */
function prepareQuickMenu() {
  const draw = () => !state.quickMenu.open && renderQuickMenu();
  const wait = setTimeout(() => (window.requestIdleCallback ? window.requestIdleCallback(draw) : draw()), PREPARE_AFTER_MS);
  if (typeof wait.unref === 'function') wait.unref();
}

setTimeout(() => afterBoot(prepareQuickMenu)); // boot.js n'est pas encore lu : les modules se citent en rond
