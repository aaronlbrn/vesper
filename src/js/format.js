/* Mise en forme des textes, durées et tailles */
import { getIntlLocale, getLocale, t } from './i18n.js';

// Minuscules sans accents, pour que « pokemon » trouve « Pokémon »
export function normalizeText(text) {
  return String(text)
    .normalize('NFD')
    .replace(/[\u0300-\u036f]/g, '')
    .replace(/[’`]/g, "'")
    .toLowerCase();
}

export function formatRes(res) {
  if (!res || res === 'native') return t('format.res_native');
  return res.replace('x', '×');
}

export function formatHz(hz) {
  if (!hz || hz === 0) return t('format.hz_native');
  return `${hz} Hz`;
}

export function formatHdr(hdr) {
  if (hdr === 'on') return t('format.hdr_on');
  if (hdr === 'off') return t('format.hdr_off');
  return t('format.hdr_keep');
}

export function formatTrackTime(ms) {
  const totalSec = Math.max(0, Math.floor((ms || 0) / 1000));
  const h = Math.floor(totalSec / 3600);
  const m = Math.floor((totalSec % 3600) / 60);
  const s = totalSec % 60;
  const pad = (n) => String(n).padStart(2, '0');
  return h > 0 ? `${h}:${pad(m)}:${pad(s)}` : `${m}:${pad(s)}`;
}

export function formatClipLength(seconds) {
  const total = Math.round(seconds || 0);
  return `${Math.floor(total / 60)}:${String(total % 60).padStart(2, '0')}`;
}

/** 21:05, ou 9:05 PM pour qui compte sur 12 heures : l'anglais de Windows (États-Unis, Royaume-Uni…) décide */
export function formatTime(date) {
  const locale = (navigator.languages || []).find((l) => l.split('-')[0] === getLocale()) || getIntlLocale();
  const { hour12 } = new Intl.DateTimeFormat(locale, { hour: 'numeric' }).resolvedOptions();
  return date.toLocaleTimeString(locale, { hour: hour12 ? 'numeric' : '2-digit', minute: '2-digit' });
}

/** L'âge conseillé en Europe (PEGI), sans son logo : il est réservé aux éditeurs. '!' : accord parental */
export function ageBadgeHtml(age) {
  if (!['3', '7', '12', '16', '18', '!'].includes(String(age))) return '';
  const parental = age === '!';
  const name = parental ? t('hub.pegi_parental') : t('hub.pegi_age', { age });
  return `<span class="age-badge" role="img" aria-label="${escapeHtml(name)}">${parental ? '!' : `${age}+`}</span>`;
}

export function formatMoment(unix) {
  return new Date(unix * 1000).toLocaleString(getIntlLocale(), {
    day: 'numeric',
    month: 'long',
    hour: '2-digit',
    minute: '2-digit'
  });
}

/** « hier », « il y a 3 jours » : au canapé, la date exacte ne dit rien */
export function formatWhen(unix, now = Date.now()) {
  const relative = new Intl.RelativeTimeFormat(getIntlLocale(), { numeric: 'auto' });
  const minutes = Math.floor((now - unix * 1000) / 60000);
  if (minutes < 1) return relative.format(0, 'second');
  if (minutes < 60) return relative.format(-minutes, 'minute');
  const day = (ms) => new Date(ms).setHours(0, 0, 0, 0);
  const days = Math.round((day(now) - day(unix * 1000)) / 86400000);
  if (days < 7) return relative.format(-days, 'day');
  if (days < 30) return relative.format(-Math.floor(days / 7), 'week');
  if (days < 365) return relative.format(-Math.floor(days / 30), 'month');
  return relative.format(-Math.floor(days / 365), 'year');
}

export const capitalize = (text) => text.charAt(0).toLocaleUpperCase(getIntlLocale()) + text.slice(1);

export function formatPlayed(seconds) {
  const minutes = Math.floor(seconds / 60);
  if (minutes < 60) return t('format.minutes', { count: minutes });
  const hours = Math.floor(minutes / 60);
  return hours < 10 && minutes % 60
    ? t('format.hours_minutes', { hours, minutes: String(minutes % 60).padStart(2, '0') })
    : t('format.hours', { hours: hours.toLocaleString(getIntlLocale()) });
}

/** Le même seuil partout : l'en-tête, le Centre de contrôle, la lumière de la manette, et en jeu (overlay.rs) */
export function isLowBattery(battery) {
  return Boolean(battery && !battery.charging && !battery.plugged_in && battery.percent <= 20);
}

export function formatBytes(bytes) {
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

export function remainingTime({ downloaded, total, speed }) {
  if (!speed || !total || downloaded == null || downloaded >= total) return '';
  const minutes = Math.ceil((total - downloaded) / speed / 60);
  if (minutes < 60) return t('format.minutes', { count: minutes });
  return t('format.hours_minutes', {
    hours: Math.floor(minutes / 60),
    minutes: String(minutes % 60).padStart(2, '0')
  });
}

export function escapeHtml(str) {
  return String(str)
    .replace(/&/g, '&amp;')
    .replace(/</g, '&lt;')
    .replace(/>/g, '&gt;')
    .replace(/"/g, '&quot;')
    .replace(/'/g, '&#39;');
}

/** Safe CSS `url("...")` value blocking quote/paren breakout and control characters. */
export function safeCssUrl(url) {
  const s = String(url || '').trim();
  if (!s || /[\r\n\0]/.test(s)) return 'none';
  const escaped = s.replace(/\\/g, '\\\\').replace(/"/g, '\\"').replace(/'/g, "\\'").replace(/\)/g, '\\)');
  return `url("${escaped}")`;
}

/** Validated #RRGGBB hex color for inline styles. */
export function safeColor(color, fallback = '#7db4ff') {
  const s = String(color || '').trim();
  return /^#[0-9a-fA-F]{6}$/.test(s) ? s : fallback;
}

/* Profil et succès */

export const plural = (n, word) => `${n.toLocaleString(getIntlLocale())} ${word}${n > 1 ? 's' : ''}`;

export function formatUnlockDate(unix) {
  if (!unix) return t('format.unlocked');
  return new Date(unix * 1000).toLocaleDateString(getIntlLocale(), { day: 'numeric', month: 'short', year: 'numeric' });
}

export function formatSizeMb(bytes) {
  if (!bytes || bytes < 1024) return t('format.size_mb_lt_01');
  const mb = bytes / (1024 * 1024);
  const loc = getIntlLocale();
  const num =
    loc === 'fr-FR'
      ? mb.toFixed(mb >= 10 ? 0 : 1).replace('.', ',')
      : mb.toLocaleString(loc, { minimumFractionDigits: mb >= 10 ? 0 : 1, maximumFractionDigits: mb >= 10 ? 0 : 1 });
  return `${num} ${t('format.unit_mb')}`;
}
