/* Historique des notifications et « Ne pas déranger ».
   Servent à l'interface et à la fenêtre au-dessus du jeu, qui partagent ce que la page garde sur ce PC */
import { PROFILE_KEY } from './constants.js';
import { prefs } from './prefs.js';
import type { NotificationLike } from './types.js';

export interface NotifLogEntry {
  at: number;
  kind: string;
  title: string;
  body: string;
}

export interface NotifLog {
  seen: number;
  list: NotifLogEntry[];
}

const MAX = 50;
const ECHO_MS = 3000;

// Le reste (son changé, manette connectée…) ne sert qu'un instant
const KEPT = new Set(['trophy', 'clip', 'update', 'error', 'battery', 'warning', 'picture', 'gift']);
const IMPORTANT = new Set(['error', 'battery', 'update']);

/** `watching` : une vidéo est en plein écran. Une manette perdue en pleine partie (`until_closed`) est importante */
export function isAllowed(notif: NotificationLike, watching = false) {
  // Un clip répond à un geste du joueur ; l'avertissement de la minuterie lui laisse le temps d'enregistrer sa partie
  if (notif.kind === 'clip' || notif.kind === 'warning' || (notif.text && notif.text.title.startsWith('clips.'))) return true;
  const level = watching ? 'none' : prefs.notify;
  if (level === 'none') return false;
  return level !== 'important' || IMPORTANT.has(notif.kind ?? '') || Boolean(notif.until_closed);
}

/** Chaque joueur a son historique */
export function logKey() {
  let id: string | null | undefined = null;
  try {
    const raw = localStorage.getItem(PROFILE_KEY);
    if (raw) ({ id } = JSON.parse(raw) as { id?: string | null });
  } catch (_) {}
  return `vesper.notifs.${id || 'owner'}`;
}

// Un clip pris en jeu est annoncé par le moteur et par l'interface
const isEcho = (a: NotifLogEntry, b: NotifLogEntry | undefined) =>
  Boolean(b && Math.abs(a.at - b.at) < ECHO_MS && a.kind === b.kind && a.title === b.title && (a.kind === 'clip' || a.body === b.body));

/** Les plus récentes d'abord : { seen, list: [{ at, kind, title, body }] } */
export function readLog(): NotifLog {
  try {
    const raw = localStorage.getItem(logKey());
    if (!raw) return { seen: 0, list: [] };
    const { seen, list } = JSON.parse(raw) as { seen?: unknown; list: NotifLogEntry[] };
    return { seen: Number(seen) || 0, list: list.filter((entry, i) => entry && entry.title && !isEcho(entry, list[i - 1])) };
  } catch (_) {
    return { seen: 0, list: [] };
  }
}

function writeLog(log: NotifLog) {
  try {
    localStorage.setItem(logKey(), JSON.stringify(log));
  } catch (_) {}
}

/** Garde ce message s'il vaut d'être relu, ou s'il n'a pas été montré */
export function keepNotification({ kind, title, body }: Pick<NotificationLike, 'kind' | 'title' | 'body'>, wasShown = true, at = Date.now()) {
  if (!title || (wasShown && !KEPT.has(kind ?? ''))) return;
  const entry: NotifLogEntry = { at, kind: kind || 'info', title: String(title), body: String(body || '') };
  const log = readLog();
  if (isEcho(entry, log.list[0])) return;
  writeLog({ ...log, list: [entry, ...log.list].slice(0, MAX) });
  window.dispatchEvent(new window.Event('vesper-notifs'));
}

export function unreadCount() {
  const { seen, list } = readLog();
  return list.filter((entry) => entry.at > seen).length;
}

export function markLogSeen(now = Date.now()) {
  const log = readLog();
  if (log.list.some((entry) => entry.at > log.seen)) writeLog({ ...log, seen: Math.max(now, log.list[0].at) });
}

export const clearLog = () => writeLog({ seen: Date.now(), list: [] });
