/* Page Notifications du Centre de contrôle : ce qui s'est passé, et ce qui a le droit de s'afficher */
import { installAppUpdate } from './app-update.js';
import { openClips } from './clips.js';
import { sayDone } from './feedback.js';
import { capitalize, formatTime, formatWhen } from './format.js';
import { openGifts, getGifts } from './free-games.js';
import { openGameHub } from './game-hub.js';
import { t } from './i18n.js';
import { gameOfMessage, openCoverChoice } from './missing-covers.js';
import { clearLog, readLog } from './notif-log.js';
import type { NotifLogEntry } from './notif-log.js';
import { NOTIF_ICONS } from './notifications.js';
import { prefs, setPref } from './prefs.js';
import { openAchievements } from './profile.js';
import { openSettings } from './settings.js';
import { state } from './state.js';
import type { QuickItem } from './types.js';

const LEVELS = ['all', 'important', 'none'];

/** 21:05 ; hier : « Hier, 21:05 » ; plus loin, l'heure ne dit plus rien */
export function momentText(at: number, now = Date.now()) {
  const day = (ms: number) => new Date(ms).setHours(0, 0, 0, 0);
  const days = Math.round((day(now) - day(at)) / 86400000);
  if (days <= 0) return formatTime(new Date(at));
  const when = capitalize(formatWhen(at / 1000, now));
  return days < 7 ? `${when}, ${formatTime(new Date(at))}` : when;
}

/** Le jeu dont parle le message : le nom le plus long, pour ne pas confondre un jeu et sa suite */
function gameNamed(text: string) {
  const low = ` ${text.toLowerCase()} `;
  return state.games
    .filter((g) => g.title.length > 2 && low.includes(g.title.toLowerCase()))
    .sort((a, b) => b.title.length - a.title.length)[0];
}

/** Ce que ✕ ouvre, ou `null` s'il n'y a rien à voir */
function targetOf({ kind, title, body }: NotifLogEntry): (() => unknown) | null {
  if (kind === 'clip') return openClips;
  if (kind === 'trophy') {
    const { recent = [], games = [] } = state.achievements || {};
    const unlocked = recent.find((a) => a.title === title);
    const progress = unlocked && games.find((g) => g.key === unlocked.game_key);
    return () => {
      if (!progress) return openSettings('profile');
      document.body.classList.add('settings-open');
      openAchievements(progress);
      state.settings.back = null;
    };
  }
  if (kind === 'gift') return getGifts().length ? openGifts : null;
  if (kind === 'picture') {
    const game = gameOfMessage(body);
    return game ? () => openCoverChoice(game) : null;
  }
  const { state: ready, version } = state.appUpdate || {};
  if (kind === 'update' && ready === 'ready' && version && title.includes(version)) return installAppUpdate;
  const game = ['update', 'error', 'info', 'success'].includes(kind) ? gameNamed(`${title} ${body}`) : undefined;
  if (game) return () => openGameHub(game.id);
  if (kind === 'update') return () => openSettings('updates');
  return null;
}

/** `openPage` ouvre une autre page du menu, `redraw` redessine celle-ci */
export function getNotifItems(openPage: (page: string) => unknown, redraw: () => unknown): QuickItem[] {
  const change = (delta = 1) => {
    setPref('notify', LEVELS[(LEVELS.indexOf(prefs.notify) + delta + LEVELS.length) % LEVELS.length]);
    redraw();
  };
  return [
    { label: t('notifs.show'), sub: t(`notifs.${prefs.notify}`), adjust: change, keepOpen: true, run: () => change() },
    ...readLog().list.map((entry) => {
      const toPad = entry.kind === 'battery';
      const open = toPad ? () => openPage('pad') : targetOf(entry);
      return {
        label: entry.title,
        note: entry.body,
        sub: momentText(entry.at),
        icon: NOTIF_ICONS[entry.kind] || NOTIF_ICONS.info,
        iconClass: `ps-notif-${entry.kind}`,
        confirmLabel: open ? t('quick.card.see') : null,
        inert: !open,
        keepOpen: toPad || !open,
        run: open || (() => {})
      };
    })
  ];
}

export function notifSubtitle() {
  if (prefs.notify !== 'all') return t(`notifs.${prefs.notify}_sub`);
  return readLog().list.length ? '' : t('notifs.empty');
}

export function clearNotifs() {
  clearLog();
  sayDone(t('notifs.cleared'));
}
