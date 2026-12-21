/* Mise en forme des textes, durées et tailles */

// Minuscules sans accents, pour que « pokemon » trouve « Pokémon »
export function normalizeText(text) {
  return String(text)
    .normalize('NFD')
    .replace(/[\u0300-\u036f]/g, '')
    .replace(/[’`]/g, "'")
    .toLowerCase();
}

export function formatRes(res) {
  if (!res || res === 'native') return 'Résolution native';
  return res.replace('x', '×');
}

export function formatHz(hz) {
  if (!hz || hz === 0) return 'Hz natifs';
  return `${hz} Hz`;
}

export function formatHdr(hdr) {
  if (hdr === 'on') return 'HDR Oui';
  if (hdr === 'off') return 'HDR Non (SDR)';
  return 'HDR Inchangé';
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

export function formatMoment(unix) {
  return new Date(unix * 1000).toLocaleString('fr-FR', {
    day: 'numeric',
    month: 'long',
    hour: '2-digit',
    minute: '2-digit'
  });
}

export function formatPlayed(seconds) {
  const minutes = Math.floor(seconds / 60);
  if (minutes < 60) return `${minutes} min`;
  const hours = Math.floor(minutes / 60);
  return hours < 10 && minutes % 60 ? `${hours} h ${String(minutes % 60).padStart(2, '0')}` : `${hours.toLocaleString('fr-FR')} h`;
}

export function formatBytes(bytes) {
  const units = ['o', 'Ko', 'Mo', 'Go', 'To'];
  let value = bytes;
  let unit = 0;
  while (value >= 1000 && unit < units.length - 1) {
    value /= 1000;
    unit += 1;
  }
  return `${value.toLocaleString('fr-FR', { maximumFractionDigits: value < 10 && unit > 1 ? 1 : 0 })} ${units[unit]}`;
}

export function remainingTime({ downloaded, total, speed }) {
  if (!speed || !total || downloaded == null || downloaded >= total) return '';
  const minutes = Math.ceil((total - downloaded) / speed / 60);
  if (minutes < 60) return `${minutes} min`;
  return `${Math.floor(minutes / 60)} h ${String(minutes % 60).padStart(2, '0')}`;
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

export const plural = (n, word) => `${n.toLocaleString('fr-FR')} ${word}${n > 1 ? 's' : ''}`;

export function formatUnlockDate(unix) {
  if (!unix) return 'Débloqué';
  return new Date(unix * 1000).toLocaleDateString('fr-FR', { day: 'numeric', month: 'short', year: 'numeric' });
}

export function formatSizeMb(bytes) {
  if (!bytes || bytes < 1024) return '< 0,1 Mo';
  const mb = bytes / (1024 * 1024);
  return `${mb.toFixed(mb >= 10 ? 0 : 1).replace('.', ',')} Mo`;
}
