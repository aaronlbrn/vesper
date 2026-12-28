/* Mise en forme des textes, durées et tailles */
import { PEGI_LOGOS } from './constants.js';
import { getIntlLocale, getLocale, t } from './i18n.js';
import type { GameUpdate } from './backend-types.js';

// Minuscules sans accents, pour que « pokemon » trouve « Pokémon »
export function normalizeText(text: unknown) {
  return String(text)
    .normalize('NFD')
    .replace(/[\u0300-\u036f]/g, '')
    .replace(/[’`]/g, "'")
    .toLowerCase();
}

/** Un dossier de captures ne garde ni les « : » ni les « ? » du nom de son jeu : seuls les lettres et les chiffres comptent */
export const nameKey = (title: unknown) => normalizeText(title || '').replace(/[^\p{L}\p{N}]+/gu, ' ').trim();

export function formatRes(res: string | null | undefined) {
  if (!res || res === 'native') return t('format.res_native');
  return res.replace('x', '×');
}

export function formatHz(hz: number | null | undefined) {
  if (!hz || hz === 0) return t('format.hz_native');
  return `${hz} Hz`;
}

export function formatHdr(hdr: string | null | undefined) {
  if (hdr === 'on') return t('format.hdr_on');
  if (hdr === 'off') return t('format.hdr_off');
  return t('format.hdr_keep');
}

export function formatTrackTime(ms: number | null | undefined) {
  const totalSec = Math.max(0, Math.floor((ms || 0) / 1000));
  const h = Math.floor(totalSec / 3600);
  const m = Math.floor((totalSec % 3600) / 60);
  const s = totalSec % 60;
  const pad = (n: number) => String(n).padStart(2, '0');
  return h > 0 ? `${h}:${pad(m)}:${pad(s)}` : `${m}:${pad(s)}`;
}

export function formatClipLength(seconds: number | null | undefined) {
  const total = Math.round(seconds || 0);
  return `${Math.floor(total / 60)}:${String(total % 60).padStart(2, '0')}`;
}

/** L'anglais de Windows (États-Unis, Royaume-Uni…) décide de l'heure et de l'ordre des dates */
const regionalLocale = () => (navigator.languages || []).find((l) => l.split('-')[0] === getLocale()) || getIntlLocale();

/** 21:05, ou 9:05 PM pour qui compte sur 12 heures : l'anglais de Windows (États-Unis, Royaume-Uni…) décide */
export function formatTime(date: Date) {
  const locale = regionalLocale();
  const { hour12 } = new Intl.DateTimeFormat(locale, { hour: 'numeric' }).resolvedOptions();
  return date.toLocaleTimeString(locale, { hour: hour12 ? 'numeric' : '2-digit', minute: '2-digit' });
}

const DAY_SIZE: Record<string, number> = { day: 2, month: 2, year: 4 };
const dayFormat = () => new Intl.DateTimeFormat(regionalLocale(), { day: '2-digit', month: '2-digit', year: 'numeric' });

/** 25/12/2025, dans l'ordre du pays */
export const formatDay = (unix: number) => dayFormat().format(new Date(unix * 1000));

/** « 25/12/2025 », « 25 12 25 », « 25122025 » ou « 2025-12-25 », en secondes. 0 si ce n'est pas un jour passé */
export function parseDay(text: string, now = new Date()) {
  const order = dayFormat().formatToParts(now).map((part) => part.type as string).filter((type) => type in DAY_SIZE);
  let numbers: string[] = text.match(/\d+/g) || [];
  if (numbers.length === 1 && numbers[0].length === 8) {
    const [digits] = numbers;
    let from = 0;
    numbers = order.map((type) => digits.slice(from, (from += DAY_SIZE[type])));
  }
  if (numbers.length !== 3) return 0;
  const types = numbers[0].length === 4 ? ['year', 'month', 'day'] : order;
  const [day, month, yearText] = ['day', 'month', 'year'].map((type) => numbers[types.indexOf(type)]);
  const year = yearText.length === 2 ? 2000 + Number(yearText) : Number(yearText);
  const date = new Date(year, Number(month) - 1, Number(day));
  const isReal = date.getFullYear() === year && date.getMonth() === Number(month) - 1 && date.getDate() === Number(day);
  if (!isReal || year <= 1970 || date > now) return 0;
  // À midi, il reste le même jour si le PC change de fuseau
  return Math.floor(Math.min(date.setHours(12), now.getTime()) / 1000);
}

/** Le logo PEGI de l'âge conseillé en Europe. '!' : accord parental */
export function pegiHtml(age: string | null | undefined, className: string) {
  const logo = PEGI_LOGOS[age!];
  if (!logo) return '';
  const name = age === '!' ? t('hub.pegi_parental') : t('hub.pegi_age', { age });
  return `<img class="${className}" src="assets/pegi/${logo}" alt="${escapeHtml(name)}" />`;
}

export function formatMoment(unix: number) {
  return new Date(unix * 1000).toLocaleString(getIntlLocale(), {
    day: 'numeric',
    month: 'long',
    hour: '2-digit',
    minute: '2-digit'
  });
}

/** « hier », « il y a 3 jours » : au canapé, la date exacte ne dit rien */
export function formatWhen(unix: number, now = Date.now()) {
  const relative = new Intl.RelativeTimeFormat(getIntlLocale(), { numeric: 'auto' });
  const minutes = Math.floor((now - unix * 1000) / 60000);
  if (minutes < 1) return relative.format(0, 'second');
  if (minutes < 60) return relative.format(-minutes, 'minute');
  const day = (ms: number) => new Date(ms).setHours(0, 0, 0, 0);
  const days = Math.round((day(now) - day(unix * 1000)) / 86400000);
  if (days < 7) return relative.format(-days, 'day');
  if (days < 30) return relative.format(-Math.floor(days / 7), 'week');
  if (days < 365) return relative.format(-Math.floor(days / 30), 'month');
  return relative.format(-Math.floor(days / 365), 'year');
}

export const capitalize = (text: string) => text.charAt(0).toLocaleUpperCase(getIntlLocale()) + text.slice(1);

export function formatPlayed(seconds: number) {
  const minutes = Math.floor(seconds / 60);
  if (minutes < 60) return t('format.minutes', { count: minutes });
  const hours = Math.floor(minutes / 60);
  return hours < 10 && minutes % 60
    ? t('format.hours_minutes', { hours, minutes: String(minutes % 60).padStart(2, '0') })
    : t('format.hours', { hours: hours.toLocaleString(getIntlLocale()) });
}

/** Une durée estimée, sans fausse précision : aux 5 minutes, à la demi-heure sous 5 h, puis à l'heure */
export function formatAbout(seconds: number) {
  const step = seconds < 57.5 * 60 ? 300 : seconds < 5 * 3600 ? 1800 : 3600;
  return formatPlayed(Math.max(1, Math.round(seconds / step)) * step);
}

/** Le même seuil partout : l'en-tête, le Centre de contrôle, la lumière de la manette, et en jeu (overlay.rs) */
/** Celle d'une manette ou du PC */
interface BatteryLike {
  percent: number;
  charging?: boolean;
  plugged_in?: boolean;
}

export function isLowBattery(battery: BatteryLike | null | undefined) {
  return Boolean(battery && !battery.charging && !battery.plugged_in && battery.percent <= 20);
}

export function formatBytes(bytes: number) {
  const units = [
    t('format.unit_b'),
    t('format.unit_kb'),
    t('format.unit_mb'),
    t('format.unit_gb'),
    t('format.unit_tb')
  ];
  let value = bytes;
  let unit = 0;
  while (value >= 1000 && unit < units.length - 1) {
    value /= 1000;
    unit += 1;
  }
  return `${value.toLocaleString(getIntlLocale(), { maximumFractionDigits: value < 10 && unit > 1 ? 1 : 0 })} ${units[unit]}`;
}

export function remainingTime({ downloaded, total, speed }: Pick<GameUpdate, 'downloaded' | 'total' | 'speed'>) {
  if (!speed || !total || downloaded == null || downloaded >= total) return '';
  const minutes = Math.ceil((total - downloaded) / speed / 60);
  if (minutes < 60) return t('format.minutes', { count: minutes });
  return t('format.hours_minutes', {
    hours: Math.floor(minutes / 60),
    minutes: String(minutes % 60).padStart(2, '0')
  });
}

export function escapeHtml(str: unknown) {
  return String(str)
    .replace(/&/g, '&amp;')
    .replace(/</g, '&lt;')
    .replace(/>/g, '&gt;')
    .replace(/"/g, '&quot;')
    .replace(/'/g, '&#39;');
}

/** Safe CSS `url("...")` value blocking quote/paren breakout and control characters. */
export function safeCssUrl(url: string | null | undefined) {
  const s = String(url || '').trim();
  if (!s || /[\r\n\0]/.test(s)) return 'none';
  const escaped = s.replace(/\\/g, '\\\\').replace(/"/g, '\\"').replace(/'/g, "\\'").replace(/\)/g, '\\)');
  return `url("${escaped}")`;
}

/** Validated #RRGGBB hex color for inline styles. */
export function safeColor(color: string | null | undefined, fallback = '#7db4ff') {
  const s = String(color || '').trim();
  return /^#[0-9a-fA-F]{6}$/.test(s) ? s : fallback;
}

/* Profil et succès */

export const plural = (n: number, word: string) => `${n.toLocaleString(getIntlLocale())} ${word}${n > 1 ? 's' : ''}`;

export function formatUnlockDate(unix: number) {
  if (!unix) return t('format.unlocked');
  return new Date(unix * 1000).toLocaleDateString(getIntlLocale(), { day: 'numeric', month: 'short', year: 'numeric' });
}

export function formatSizeMb(bytes: number) {
  if (!bytes || bytes < 1024) return t('format.size_mb_lt_01');
  const mb = bytes / (1024 * 1024);
  const loc = getIntlLocale();
  const num =
    loc === 'fr-FR'
      ? mb.toFixed(mb >= 10 ? 0 : 1).replace('.', ',')
      : mb.toLocaleString(loc, { minimumFractionDigits: mb >= 10 ? 0 : 1, maximumFractionDigits: mb >= 10 ? 0 : 1 });
  return `${num} ${t('format.unit_mb')}`;
}
