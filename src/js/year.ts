/* Bilan de l'année : quelques pages plein écran, fabriquées avec ce qui est déjà sur le PC */
import { invokeBackend } from './backend.js';
import { padHintsHtml } from './controller-help.js';
import { inkOn } from './constants.js';
import { refreshGlyphs, showToast } from './feedback.js';
import { escapeHtml, formatPlayed, safeColor } from './format.js';
import { avatarHtml } from './header.js';
import { getIntlLocale, t, tCount } from './i18n.js';
import { allSessions } from './play-time.js';
import { requirePro } from './pro.js';
import { OWNER, hasTauri, state } from './state.js';
import type { Overview, Session } from './backend-types.js';
import type { YearPage } from './types.js';

const monthLabel = (i: number) => t(`year.month.${i}`);
const dayLabel = (i: number) => t(`year.day.${i}`);
// Suivis par Playnite sans être des jeux
const NOT_GAMES = /^(stremio|spotify|netflix|youtube|wallpaper engine|discord|kodi|plex)\b/i;

const games = (n: number) => tCount(n, 'year.games_one', 'year.games_other');
const daysCount = (n: number) => tCount(n, 'year.days_one', 'year.days_other');
const sessionsCount = (n: number) => tCount(n, 'year.sessions_one', 'year.sessions_other');
const dayOf = (unix: number) => {
  const intl = getIntlLocale();
  const formatted = new Date(unix * 1000).toLocaleDateString(intl, { day: 'numeric', month: 'long' });
  return intl.startsWith('fr') ? formatted.replace(/^1 /, '1er ') : formatted;
};
const largest = (list: number[]) => list.reduce((best, value, i) => (value > list[best] ? i : best), 0);

export interface YearGame {
  id: string;
  title: string;
  seconds: number;
  times: number;
}

/** Tout ce que les pages montrent */
export function yearReview(year: number) {
  const sessions = allSessions().filter((s) => new Date(s.start * 1000).getFullYear() === year && !NOT_GAMES.test(s.title));
  const byGame = new Map<string, YearGame>();
  const months = Array(12).fill(0);
  const days = Array(7).fill(0);
  const hours = Array(24).fill(0);
  const dates = new Set<string>();
  let total = 0;
  let longest = null as Session | null;
  sessions.forEach((s) => {
    const at = new Date(s.start * 1000);
    const entry = byGame.get(s.game_id) || { id: s.game_id, title: s.title, seconds: 0, times: 0 };
    entry.seconds += s.seconds;
    entry.times += 1;
    byGame.set(s.game_id, entry);
    total += s.seconds;
    months[at.getMonth()] += s.seconds;
    days[at.getDay()] += s.seconds;
    hours[at.getHours()] += s.seconds;
    dates.add(at.toDateString());
    if (!longest || s.seconds > longest.seconds) longest = s;
  });
  // Les comptes des boutiques sont ceux du premier joueur
  const trophies = (state.profile.id === OWNER && state.achievements) || ({} as Partial<Overview>);
  return {
    year,
    total,
    since: sessions.length ? sessions[0].start : 0,
    count: sessions.length,
    daysPlayed: dates.size,
    top: [...byGame.values()].sort((a, b) => b.seconds - a.seconds),
    months,
    day: largest(days),
    hour: largest(hours),
    longest,
    trophies: trophies.year_count || 0,
    rarest: trophies.year_rarest || null
  };
}

export type YearReview = ReturnType<typeof yearReview>;

const gameOf = (entry: Pick<YearGame, 'id'> | null | undefined) =>
  entry ? state.games.find((g) => g.id === entry.id) || null : null;

const picture = (entry: Pick<YearGame, 'id'> | null | undefined) => {
  const game = gameOf(entry);
  return game && (game.hero_data_url || game.cover_data_url);
};

const cover = (entry: Pick<YearGame, 'id'> | null | undefined) => gameOf(entry)?.cover_data_url;

const coverHtml = (entry: YearGame) => {
  const game = gameOf(entry);
  return game && game.cover_data_url
    ? `<img src="${escapeHtml(game.cover_data_url)}" alt="" />`
    : `<span class="year-nocover">${escapeHtml(entry.title)}</span>`;
};

function moment(hour: number) {
  if (hour < 5) return t('year.moment_night');
  if (hour < 12) return t('year.moment_morning');
  if (hour < 18) return t('year.moment_afternoon');
  return t('year.moment_evening');
}

function pagesOf(r: YearReview): YearPage[] {
  const intl = getIntlLocale();
  if (!r.count) {
    return [{ html: `<h2>${escapeHtml(t('year.empty_title', { year: r.year }))}</h2><p>${escapeHtml(t('year.empty_desc'))}</p>` }];
  }
  const best = r.top[0];
  const month = Math.max(...r.months);
  const hasPlayniteData = Boolean(state.play && Array.isArray(state.play.playnite) && state.play.playnite.length);
  const pages: YearPage[] = [
    {
      image: picture(best),
      cover: cover(best),
      html: `<h2>${escapeHtml(t('year.intro_title', { name: state.profile.name, year: r.year }))}</h2>
        <p class="year-huge">${formatPlayed(r.total)}</p>
        <p>${escapeHtml(t('year.intro_summary', { games: games(r.top.length), days: daysCount(r.daysPlayed) }))}</p>
        <p class="year-note">${escapeHtml(t(hasPlayniteData ? 'year.intro_note_playnite' : 'year.intro_note_vesper', { date: dayOf(r.since) }))}</p>`
    },
    {
      image: picture(best),
      html: `<h2>${escapeHtml(t('year.goty_title'))}</h2>
        <div class="year-best">${coverHtml(best)}<div>
          <p class="year-title">${escapeHtml(best.title)}</p>
          <p class="year-huge">${formatPlayed(best.seconds)}</p>
          <p>${escapeHtml(t('year.goty_summary', { sessions: sessionsCount(best.times), pct: Math.round((best.seconds * 100) / r.total) }))}</p>
        </div></div>`
    }
  ];
  if (r.top.length > 1) {
    pages.push({
      image: picture(r.top[1]),
      html: `<h2>${escapeHtml(t('year.top_title'))}</h2>
        <ol class="year-top">${r.top
          .slice(0, 5)
          .map(
            (g, i) =>
              `<li><b>${i + 1}</b>${coverHtml(g)}<span>${escapeHtml(g.title)}</span><i><em style="width:${(g.seconds * 100) / best.seconds}%"></em></i><strong>${formatPlayed(g.seconds)}</strong></li>`
          )
          .join('')}</ol>`
    });
  }
  pages.push(
    {
      html: `<h2>${escapeHtml(t('year.months_title'))}</h2>
        <div class="year-months">${r.months
          .map(
            (s, i) =>
              `<div class="${s === month ? 'is-best' : ''}"><strong>${s >= 3600 ? escapeHtml(t('format.hours', { hours: Math.floor(s / 3600).toLocaleString(intl) })) : ''}</strong><i style="height:${(s * 100) / month}%"></i><span>${escapeHtml(monthLabel(i))}</span></div>`
          )
          .join('')}</div>`
    },
    {
      image: picture({ id: r.longest!.game_id }),
      cover: cover({ id: r.longest!.game_id }),
      html: `<h2>${escapeHtml(t('year.habits_title'))}</h2>
        <p class="year-title">${escapeHtml(t('year.habits_when', { day: dayLabel(r.day), moment: moment(r.hour) }))}</p>
        <p>${t('year.habits_longest', { duration: `<b>${formatPlayed(r.longest!.seconds)}</b>`, game: escapeHtml(r.longest!.title), date: escapeHtml(dayOf(r.longest!.start)) })}</p>`
    }
  );
  if (r.trophies) {
    pages.push({
      html: `<h2>${escapeHtml(t('year.trophies_title'))}</h2>
        <p class="year-huge">${r.trophies.toLocaleString(intl)}</p>
        <p>${escapeHtml(tCount(r.trophies, 'year.trophies_one', 'year.trophies_other'))}</p>
        ${
          r.rarest
            ? `<div class="year-trophy">${r.rarest.icon ? `<img src="${escapeHtml(r.rarest.icon)}" alt="" />` : ''}<div><b>${escapeHtml(r.rarest.title)}</b><span>${escapeHtml(r.rarest.game_title)}${
                r.rarest.rarity ? ` · ${escapeHtml(t('year.rarest_pct', { pct: r.rarest.rarity.toLocaleString(intl, { maximumFractionDigits: 1 }) }))}` : ''
              }</span></div></div>`
            : ''
        }`
    });
  }
  const profileBg = safeColor(state.profile.color);
  pages.push({
    isCard: true,
    image: picture(best),
    html: `<div class="year-card">
      <header><span class="settings-avatar" style="background:${profileBg};color:${inkOn(profileBg)}">${avatarHtml()}</span><div><b>${escapeHtml(state.profile.name)}</b><span>${escapeHtml(t('profile.year_review', { year: r.year }))}</span></div></header>
      <dl>
        <div><dt>${escapeHtml(t('hub.playtime'))}</dt><dd>${formatPlayed(r.total)}</dd></div>
        <div><dt>${escapeHtml(t('nav.games'))}</dt><dd>${r.top.length}</dd></div>
        <div><dt>${escapeHtml(t('year.card_sessions'))}</dt><dd>${r.count.toLocaleString(intl)}</dd></div>
        <div><dt>${escapeHtml(t('hub.achievements'))}</dt><dd>${r.trophies.toLocaleString(intl)}</dd></div>
      </dl>
      <div class="year-covers">${r.top.slice(0, 5).map(coverHtml).join('')}</div>
      <div class="year-actions">
        <button type="button" class="year-export-btn" id="btnYearExport" data-year-export>${escapeHtml(t('year.export_png'))}</button>
      </div>
    </div>`
  });
  return pages;
}

function roundRectPath(ctx: CanvasRenderingContext2D, x: number, y: number, w: number, h: number, r: number) {
  const radius = Math.min(r, w / 2, h / 2);
  ctx.beginPath();
  ctx.moveTo(x + radius, y);
  ctx.arcTo(x + w, y, x + w, y + h, radius);
  ctx.arcTo(x + w, y + h, x, y + h, radius);
  ctx.arcTo(x, y + h, x, y, radius);
  ctx.arcTo(x, y, x + w, y, radius);
  ctx.closePath();
}

function isImageExportSafe(img: HTMLImageElement) {
  try {
    const probe = document.createElement('canvas');
    probe.width = 1;
    probe.height = 1;
    const pctx = probe.getContext('2d');
    if (!pctx) return false;
    pctx.drawImage(img, 0, 0, 1, 1);
    probe.toDataURL('image/png');
    return true;
  } catch (_) {
    return false;
  }
}

function loadImageSafe(src: string | null | undefined) {
  if (!src || typeof Image === 'undefined') return Promise.resolve(null);
  return new Promise<HTMLImageElement | null>((resolve) => {
    let settled = false;
    const finish = (value: HTMLImageElement | null) => {
      if (settled) return;
      settled = true;
      clearTimeout(timer);
      resolve(value);
    };
    const img = new Image();
    if (!String(src).startsWith('data:')) img.crossOrigin = 'anonymous';
    const timer = setTimeout(() => finish(null), 4000);
    img.onload = () => {
      if (img.naturalWidth > 0 && img.naturalHeight > 0 && isImageExportSafe(img)) finish(img);
      else finish(null);
    };
    img.onerror = () => finish(null);
    try {
      img.src = src;
    } catch (_) {
      finish(null);
    }
  });
}

function fitText(ctx: CanvasRenderingContext2D, text: string | null, maxWidth: number) {
  const str = String(text || '');
  if (ctx.measureText(str).width <= maxWidth) return str;
  let end = str.length;
  while (end > 1 && ctx.measureText(`${str.slice(0, end)}…`).width > maxWidth) end -= 1;
  return `${str.slice(0, end)}…`;
}

function wrapLines(ctx: CanvasRenderingContext2D, text: string | null, maxWidth: number, maxLines: number) {
  const words = String(text || '').split(/\s+/).filter(Boolean);
  const lines = [];
  let current = '';
  for (const word of words) {
    const test = current ? `${current} ${word}` : word;
    if (ctx.measureText(test).width <= maxWidth || !current) {
      current = test;
    } else {
      lines.push(current);
      current = word;
      if (lines.length === maxLines - 1) break;
    }
  }
  if (current && lines.length < maxLines) lines.push(current);
  return lines.map((line, i) => (i === maxLines - 1 ? fitText(ctx, line, maxWidth) : line));
}

let exportingYearPng = false;

/** Génère une carte récapitulative PNG 1600×1000 et l’enregistre sur le PC (ou la télécharge) */
export async function exportYearReviewPng(review: YearReview | null) {
  if (!review || exportingYearPng) return null;
  const canvas = document.createElement('canvas');
  canvas.width = 1600;
  canvas.height = 1000;
  let ctx = null;
  try {
    ctx = canvas.getContext && canvas.getContext('2d');
  } catch (_) {
    ctx = null;
  }
  if (!ctx) {
    showToast(t('year.export_canvas_error'), true);
    return null;
  }

  exportingYearPng = true;
  try {
    const W = 1600;
    const H = 1000;
    const padX = 72;
    const fontSans = 'Sora, "Segoe UI", system-ui, sans-serif';
    const profileColor = safeColor(state.profile.color);
    const accent =
      (typeof getComputedStyle === 'function' &&
        getComputedStyle(document.documentElement).getPropertyValue('--accent').trim()) ||
      profileColor;

    // 1. Fond dégradé sombre + lueur subtile aux couleurs du thème / profil
    const bg = ctx.createLinearGradient(0, 0, W, H);
    bg.addColorStop(0, '#0b0d11');
    bg.addColorStop(1, '#141c2e');
    ctx.fillStyle = bg;
    ctx.fillRect(0, 0, W, H);

    ctx.save();
    ctx.globalAlpha = 0.18;
    const glowTop = ctx.createRadialGradient(260, 120, 40, 260, 120, 760);
    glowTop.addColorStop(0, profileColor);
    glowTop.addColorStop(1, 'transparent');
    ctx.fillStyle = glowTop;
    ctx.fillRect(0, 0, W, H);

    ctx.globalAlpha = 0.14;
    const glowRight = ctx.createRadialGradient(W - 180, H - 140, 40, W - 180, H - 140, 720);
    glowRight.addColorStop(0, accent);
    glowRight.addColorStop(1, 'transparent');
    ctx.fillStyle = glowRight;
    ctx.fillRect(0, 0, W, H);
    ctx.restore();

    // Cadre discret autour de la carte
    ctx.save();
    roundRectPath(ctx, 24, 24, W - 48, H - 48, 28);
    ctx.strokeStyle = 'rgba(255, 255, 255, 0.08)';
    ctx.lineWidth = 1.5;
    ctx.stroke();
    ctx.restore();

    // 2. En-tête : badge profil, nom du joueur, "Bilan {year}", et « vesper »
    const badgeR = 44;
    const badgeCx = padX + badgeR;
    const badgeCy = 122;
    ctx.save();
    ctx.beginPath();
    ctx.arc(badgeCx, badgeCy, badgeR, 0, Math.PI * 2);
    ctx.fillStyle = profileColor;
    ctx.fill();
    ctx.lineWidth = 3;
    ctx.strokeStyle = 'rgba(255, 255, 255, 0.25)';
    ctx.stroke();

    const playerName = (state.profile.name || t('profile.default_name')).trim() || t('profile.default_name');
    const initial = playerName.charAt(0).toUpperCase();
    ctx.fillStyle = inkOn(profileColor);
    ctx.font = `700 40px ${fontSans}`;
    ctx.textAlign = 'center';
    ctx.textBaseline = 'middle';
    ctx.fillText(initial, badgeCx, badgeCy + 2);
    ctx.restore();

    ctx.save();
    ctx.textAlign = 'left';
    ctx.textBaseline = 'alphabetic';
    ctx.fillStyle = '#f5f7fb';
    ctx.font = `700 44px ${fontSans}`;
    ctx.fillText(fitText(ctx, playerName, 880), badgeCx + badgeR + 28, badgeCy - 2);

    ctx.fillStyle = 'rgba(220, 230, 248, 0.72)';
    ctx.font = `500 24px ${fontSans}`;
    ctx.fillText(t('profile.year_review', { year: review.year }), badgeCx + badgeR + 28, badgeCy + 34);

    // Le nom, écrit comme dans l'en-tête
    ctx.textAlign = 'right';
    ctx.fillStyle = 'rgba(255, 255, 255, 0.88)';
    ctx.font = `700 40px ${fontSans}`;
    ctx.fillText('vesper', W - padX, badgeCy + 12);
    ctx.restore();

    // Filet séparateur
    ctx.fillStyle = 'rgba(255, 255, 255, 0.09)';
    ctx.fillRect(padX, 194, W - padX * 2, 1);

    // 3. 4 tuiles KPI
    const intl = getIntlLocale();
    const kpis = [
      { label: t('year.kpi_playtime'), value: formatPlayed(review.total) },
      { label: t('year.kpi_games'), value: review.top.length.toLocaleString(intl) },
      { label: t('year.kpi_sessions'), value: review.count.toLocaleString(intl) },
      { label: t('year.kpi_achievements'), value: (review.trophies || 0).toLocaleString(intl) }
    ];
    const kpiGap = 24;
    const kpiW = (W - padX * 2 - kpiGap * 3) / 4;
    const kpiH = 172;
    const kpiY = 228;

    kpis.forEach((kpi, idx) => {
      const x = padX + idx * (kpiW + kpiGap);
      ctx.save();
      roundRectPath(ctx, x, kpiY, kpiW, kpiH, 20);
      ctx.fillStyle = 'rgba(255, 255, 255, 0.05)';
      ctx.fill();
      ctx.strokeStyle = 'rgba(255, 255, 255, 0.10)';
      ctx.lineWidth = 1.5;
      ctx.stroke();

      // Petite barre d'accent en haut de chaque tuile
      roundRectPath(ctx, x + 26, kpiY + 22, 36, 4, 2);
      ctx.fillStyle = idx === 0 ? profileColor : accent;
      ctx.globalAlpha = 0.85;
      ctx.fill();
      ctx.globalAlpha = 1;

      ctx.textAlign = 'left';
      ctx.textBaseline = 'alphabetic';
      ctx.fillStyle = 'rgba(210, 222, 245, 0.65)';
      ctx.font = `600 16px ${fontSans}`;
      ctx.fillText(kpi.label, x + 26, kpiY + 62);

      let fontSize = 52;
      ctx.font = `700 ${fontSize}px ${fontSans}`;
      while (fontSize > 28 && ctx.measureText(kpi.value).width > kpiW - 52) {
        fontSize -= 4;
        ctx.font = `700 ${fontSize}px ${fontSans}`;
      }
      ctx.fillStyle = '#ffffff';
      ctx.fillText(kpi.value, x + 26, kpiY + 132);
      ctx.restore();
    });

    // 4. Bandeau inférieur : Top 5 jaquettes
    const topFive = (review.top || []).slice(0, 5);
    ctx.save();
    ctx.textAlign = 'left';
    ctx.fillStyle = 'rgba(210, 222, 245, 0.72)';
    ctx.font = `600 18px ${fontSans}`;
    ctx.fillText(t('year.most_played'), padX, 450);
    ctx.restore();

    const loadedImages = await Promise.all(
      topFive.map((entry) => {
        const g = gameOf(entry);
        return loadImageSafe(g && g.cover_data_url);
      })
    );

    const coverGap = 24;
    const coverW = (W - padX * 2 - coverGap * 4) / 5;
    const coverH = 382;
    const coverY = 476;
    const totalRowW = topFive.length * coverW + Math.max(0, topFive.length - 1) * coverGap;
    const startX = topFive.length < 5 ? (W - totalRowW) / 2 : padX;

    topFive.forEach((entry, idx) => {
      const x = startX + idx * (coverW + coverGap);
      const img = loadedImages[idx];
      ctx.save();
      roundRectPath(ctx, x, coverY, coverW, coverH, 18);
      ctx.clip();

      // Fond de secours toujours dessiné
      const ph = ctx.createLinearGradient(x, coverY, x + coverW, coverY + coverH);
      ph.addColorStop(0, '#1a2338');
      ph.addColorStop(1, '#0e1320');
      ctx.fillStyle = ph;
      ctx.fillRect(x, coverY, coverW, coverH);

      let drewImg = false;
      if (img) {
        try {
          const scale = Math.max(coverW / img.naturalWidth, coverH / img.naturalHeight);
          const dw = img.naturalWidth * scale;
          const dh = img.naturalHeight * scale;
          const dx = x + (coverW - dw) / 2;
          const dy = coverY + (coverH - dh) / 2;
          ctx.drawImage(img, dx, dy, dw, dh);
          drewImg = true;
        } catch (_) {
          drewImg = false;
        }
      }

      if (!drewImg) {
        // Placeholder typographique propre
        ctx.fillStyle = 'rgba(255, 255, 255, 0.90)';
        ctx.font = `700 22px ${fontSans}`;
        ctx.textAlign = 'center';
        ctx.textBaseline = 'middle';
        const lines = wrapLines(ctx, entry.title, coverW - 36, 4);
        const lineH = 28;
        const baseY = coverY + coverH * 0.44 - ((lines.length - 1) * lineH) / 2;
        lines.forEach((line, li) => ctx.fillText(line, x + coverW / 2, baseY + li * lineH));
      }

      // Voile sombre en bas de la jaquette pour la lisibilité du titre et du temps
      const scrim = ctx.createLinearGradient(0, coverY + coverH - 130, 0, coverY + coverH);
      scrim.addColorStop(0, 'rgba(8, 11, 18, 0)');
      scrim.addColorStop(0.55, 'rgba(8, 11, 18, 0.78)');
      scrim.addColorStop(1, 'rgba(8, 11, 18, 0.94)');
      ctx.fillStyle = scrim;
      ctx.fillRect(x, coverY + coverH - 130, coverW, 130);

      // Badge de rang (#1..#5)
      roundRectPath(ctx, x + 14, coverY + 14, 44, 30, 10);
      ctx.fillStyle = 'rgba(11, 13, 17, 0.78)';
      ctx.fill();
      ctx.fillStyle = idx === 0 ? profileColor : '#ffffff';
      ctx.font = `700 16px ${fontSans}`;
      ctx.textAlign = 'center';
      ctx.textBaseline = 'middle';
      ctx.fillText(`#${idx + 1}`, x + 36, coverY + 30);

      // Titre + temps de jeu
      ctx.textAlign = 'left';
      ctx.textBaseline = 'alphabetic';
      ctx.fillStyle = '#ffffff';
      ctx.font = `700 18px ${fontSans}`;
      ctx.fillText(fitText(ctx, entry.title, coverW - 32), x + 16, coverY + coverH - 42);

      ctx.fillStyle = 'rgba(220, 232, 250, 0.78)';
      ctx.font = `600 15px ${fontSans}`;
      ctx.fillText(formatPlayed(entry.seconds), x + 16, coverY + coverH - 18);
      ctx.restore();

      // Bordure de la jaquette
      ctx.save();
      roundRectPath(ctx, x, coverY, coverW, coverH, 18);
      ctx.strokeStyle = 'rgba(255, 255, 255, 0.14)';
      ctx.lineWidth = 1.5;
      ctx.stroke();
      ctx.restore();
    });

    // 5. Pied de carte
    ctx.save();
    ctx.textAlign = 'center';
    ctx.textBaseline = 'alphabetic';
    ctx.fillStyle = 'rgba(200, 214, 240, 0.54)';
    ctx.font = `500 18px ${fontSans}`;
    ctx.fillText(t('year.generated_by', { year: review.year }), W / 2, H - 56);
    ctx.restore();

    let dataUrl;
    try {
      dataUrl = canvas.toDataURL('image/png');
    } catch (err) {
      showToast(t('year.export_error', { error: err }), true);
      return null;
    }

    if (hasTauri) {
      const savedPath = await invokeBackend('save_year_review_png', { year: review.year, dataUrl });
      showToast(t('year.export_saved', { year: review.year, path: savedPath }), false, { kind: 'success' });
      return savedPath;
    }

    const link = document.createElement('a');
    link.href = dataUrl;
    const file = `Vesper-Bilan-${review.year}.png`;
    link.download = file;
    document.body.appendChild(link);
    link.click();
    link.remove();
    showToast(t('year.export_downloaded', { year: review.year, file }), false, { kind: 'success' });
    return dataUrl;
  } catch (err) {
    showToast(t('year.export_save_error', { error: err }), true);
    return null;
  } finally {
    exportingYearPng = false;
  }
}

export const SHARP_WIDTH = 1280; // px : en dessous, une image se voit pixel par pixel sur toute la largeur d'une télé

/** Trop petite pour l'écran (Nintendo DS…), l'image ne sert que de couleur, et la jaquette vient nette devant */
function showBack(el: HTMLElement, page: YearPage, before: HTMLImageElement | null) {
  const back = el.querySelector<HTMLImageElement>('.year-back');
  if (!back) {
    el.classList.remove('is-soft');
    return;
  }
  const show = () => {
    el.classList.toggle('is-soft', back.naturalWidth < SHARP_WIDTH);
    back.classList.add('ready');
  };
  // La même image d'une page à l'autre ne clignote pas
  if (before && before.getAttribute('src') === page.image) back.classList.add('ready');
  else el.classList.remove('is-soft');
  if (back.complete && back.naturalWidth) show();
  else back.onload = show;
}

export function openYear(year = new Date().getFullYear()) {
  if (!requirePro()) return;
  const review = yearReview(year);
  state.year = { index: 0, review, pages: pagesOf(review) };
  renderYear();
}

export function closeYear() {
  state.year = null;
  const el = document.getElementById('yearReview');
  el!.classList.remove('open');
  el!.innerHTML = '';
}

function renderYear() {
  const { index, pages, review } = state.year!;
  const page = pages[index];
  const el = document.getElementById('yearReview')!;
  const before = el.querySelector<HTMLImageElement>('.year-back');
  el.classList.add('open');
  const hints = [['confirm', index === pages.length - 1 ? t('year.finish') : t('year.continue')]];
  if (page.isCard) hints.push(['west', t('year.export_png_short')]);
  hints.push(['cancel', t('common.close')]);
  el.innerHTML = `
    ${page.image ? `<img class="year-back" src="${escapeHtml(page.image)}" alt="" />` : ''}
    <div class="year-bars">${pages.map((_, i) => `<i class="${i <= index ? 'done' : ''}"></i>`).join('')}</div>
    <button type="button" class="year-close-btn" id="btnYearClose" aria-label="${escapeHtml(t('year.close_aria'))}">×</button>
    <div class="year-page">${page.html}</div>
    ${page.cover ? `<img class="year-front" src="${escapeHtml(page.cover)}" alt="" />` : ''}
    <footer>${padHintsHtml(hints)}</footer>`;
  const closeBtn = (document.getElementById('btnYearClose') as HTMLButtonElement | null);
  if (closeBtn) {
    closeBtn.onclick = (e) => {
      e.stopPropagation();
      closeYear();
    };
  }
  const exportBtn = (document.getElementById('btnYearExport') as HTMLButtonElement | null);
  if (exportBtn) {
    exportBtn.onclick = (e) => {
      e.stopPropagation();
      exportYearReviewPng(review);
    };
  }
  showBack(el, page, before);
  refreshGlyphs();
}

export function yearAction(action: string) {
  const { index, pages, review } = state.year!;
  const page = pages[index];
  if (action === 'cancel') closeYear();
  else if (action === 'west' && page && page.isCard) {
    exportYearReviewPng(review);
  } else if (action === 'confirm' || action === 'right' || action === 'rb') {
    if (index < pages.length - 1) state.year!.index += 1;
    else if (action === 'confirm') {
      closeYear();
      return;
    } else return;
    renderYear();
  } else if ((action === 'left' || action === 'lb') && index > 0) {
    state.year!.index -= 1;
    renderYear();
  }
}
