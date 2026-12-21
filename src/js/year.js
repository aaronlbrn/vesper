/* Bilan de l'année : quelques pages plein écran, fabriquées avec ce qui est déjà sur le PC */
import { invokeBackend } from './backend.js';
import { padHintsHtml } from './controller-help.js';
import { refreshGlyphs, showToast } from './feedback.js';
import { escapeHtml, formatPlayed, plural, safeColor } from './format.js';
import { avatarHtml } from './header.js';
import { allSessions } from './play-time.js';
import { OWNER, hasTauri, state } from './state.js';

const MONTHS = ['janv.', 'févr.', 'mars', 'avr.', 'mai', 'juin', 'juil.', 'août', 'sept.', 'oct.', 'nov.', 'déc.'];
const DAYS = ['le dimanche', 'le lundi', 'le mardi', 'le mercredi', 'le jeudi', 'le vendredi', 'le samedi'];
// Suivis par Playnite sans être des jeux
const NOT_GAMES = /^(stremio|spotify|netflix|youtube|wallpaper engine|discord|kodi|plex)\b/i;

const games = (n) => `${n.toLocaleString('fr-FR')} jeu${n > 1 ? 'x' : ''}`;
const dayOf = (unix) =>
  new Date(unix * 1000).toLocaleDateString('fr-FR', { day: 'numeric', month: 'long' }).replace(/^1 /, '1er ');
const largest = (list) => list.reduce((best, value, i) => (value > list[best] ? i : best), 0);

/** Tout ce que les pages montrent */
export function yearReview(year) {
  const sessions = allSessions().filter((s) => new Date(s.start * 1000).getFullYear() === year && !NOT_GAMES.test(s.title));
  const byGame = new Map();
  const months = Array(12).fill(0);
  const days = Array(7).fill(0);
  const hours = Array(24).fill(0);
  const dates = new Set();
  let total = 0;
  let longest = null;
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
  const trophies = (state.profile.id === OWNER && state.achievements) || {};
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

const gameOf = (entry) =>
  entry ? state.games.find((g) => g.id === entry.id) || null : null;

const picture = (entry) => {
  const game = gameOf(entry);
  return game && (game.hero_data_url || game.cover_data_url);
};

const coverHtml = (entry) => {
  const game = gameOf(entry);
  return game && game.cover_data_url
    ? `<img src="${escapeHtml(game.cover_data_url)}" alt="" />`
    : `<span class="year-nocover">${escapeHtml(entry.title)}</span>`;
};

function moment(hour) {
  if (hour < 5) return 'la nuit';
  if (hour < 12) return 'le matin';
  if (hour < 18) return 'l’après-midi';
  return 'le soir';
}

function pagesOf(r) {
  if (!r.count) {
    return [{ html: `<h2>Votre année ${r.year} commence à peine.</h2><p>Jouez depuis Vesper : votre bilan se remplira tout seul.</p>` }];
  }
  const best = r.top[0];
  const month = Math.max(...r.months);
  const hasPlayniteData = Boolean(state.play && Array.isArray(state.play.playnite) && state.play.playnite.length);
  const pages = [
    {
      image: picture(best),
      html: `<h2>${escapeHtml(state.profile.name)}, voici votre année ${r.year}.</h2>
        <p class="year-huge">${formatPlayed(r.total)}</p>
        <p>de jeu, dans ${games(r.top.length)}, sur ${plural(r.daysPlayed, 'jour')}.</p>
        <p class="year-note">D’après les parties notées par ${hasPlayniteData ? 'Vesper et Playnite' : 'Vesper'} depuis le ${dayOf(r.since)}.</p>`
    },
    {
      image: picture(best),
      html: `<h2>Votre jeu de l’année</h2>
        <div class="year-best">${coverHtml(best)}<div>
          <p class="year-title">${escapeHtml(best.title)}</p>
          <p class="year-huge">${formatPlayed(best.seconds)}</p>
          <p>en ${plural(best.times, 'partie')}, soit ${Math.round((best.seconds * 100) / r.total)} % de votre temps de jeu.</p>
        </div></div>`
    }
  ];
  if (r.top.length > 1) {
    pages.push({
      image: picture(r.top[1]),
      html: `<h2>Vos jeux les plus joués</h2>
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
      html: `<h2>Votre année, mois par mois</h2>
        <div class="year-months">${r.months
          .map(
            (s, i) =>
              `<div class="${s === month ? 'is-best' : ''}"><strong>${s >= 3600 ? `${Math.round(s / 3600)} h` : ''}</strong><i style="height:${(s * 100) / month}%"></i><span>${MONTHS[i]}</span></div>`
          )
          .join('')}</div>`
    },
    {
      image: picture({ id: r.longest.game_id }),
      html: `<h2>Vos habitudes</h2>
        <p class="year-title">Vous jouez surtout ${DAYS[r.day]}, ${moment(r.hour)}.</p>
        <p>Votre plus longue partie : <b>${formatPlayed(r.longest.seconds)}</b> sur ${escapeHtml(r.longest.title)}, le ${dayOf(r.longest.start)}.</p>`
    }
  );
  if (r.trophies) {
    pages.push({
      html: `<h2>Vos succès</h2>
        <p class="year-huge">${r.trophies.toLocaleString('fr-FR')}</p>
        <p>succès débloqué${r.trophies > 1 ? 's' : ''} cette année.</p>
        ${
          r.rarest
            ? `<div class="year-trophy">${r.rarest.icon ? `<img src="${escapeHtml(r.rarest.icon)}" alt="" />` : ''}<div><b>${escapeHtml(r.rarest.title)}</b><span>${escapeHtml(r.rarest.game_title)}${
                r.rarest.rarity ? ` · ${r.rarest.rarity.toLocaleString('fr-FR', { maximumFractionDigits: 1 })} % des joueurs l’ont` : ''
              }</span></div></div>`
            : ''
        }`
    });
  }
  pages.push({
    isCard: true,
    image: picture(best),
    html: `<div class="year-card">
      <header><span class="settings-avatar" style="background:${safeColor(state.profile.color)}">${avatarHtml()}</span><div><b>${escapeHtml(state.profile.name)}</b><span>Bilan ${r.year}</span></div></header>
      <dl>
        <div><dt>Temps de jeu</dt><dd>${formatPlayed(r.total)}</dd></div>
        <div><dt>Jeux</dt><dd>${r.top.length}</dd></div>
        <div><dt>Parties</dt><dd>${r.count.toLocaleString('fr-FR')}</dd></div>
        <div><dt>Succès</dt><dd>${r.trophies.toLocaleString('fr-FR')}</dd></div>
      </dl>
      <div class="year-covers">${r.top.slice(0, 5).map(coverHtml).join('')}</div>
      <div class="year-actions">
        <button type="button" class="year-export-btn" id="btnYearExport" data-year-export>Enregistrer en image (PNG)</button>
      </div>
    </div>`
  });
  return pages;
}

function roundRectPath(ctx, x, y, w, h, r) {
  const radius = Math.min(r, w / 2, h / 2);
  ctx.beginPath();
  ctx.moveTo(x + radius, y);
  ctx.arcTo(x + w, y, x + w, y + h, radius);
  ctx.arcTo(x + w, y + h, x, y + h, radius);
  ctx.arcTo(x, y + h, x, y, radius);
  ctx.arcTo(x, y, x + w, y, radius);
  ctx.closePath();
}

function isImageExportSafe(img) {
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

function loadImageSafe(src) {
  if (!src || typeof Image === 'undefined') return Promise.resolve(null);
  return new Promise((resolve) => {
    let settled = false;
    const finish = (value) => {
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

function fitText(ctx, text, maxWidth) {
  const str = String(text || '');
  if (ctx.measureText(str).width <= maxWidth) return str;
  let end = str.length;
  while (end > 1 && ctx.measureText(`${str.slice(0, end)}…`).width > maxWidth) end -= 1;
  return `${str.slice(0, end)}…`;
}

function wrapLines(ctx, text, maxWidth, maxLines) {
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
export async function exportYearReviewPng(review) {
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
    showToast('Impossible de créer l’image du bilan.', true);
    return null;
  }

  exportingYearPng = true;
  try {
    const W = 1600;
    const H = 1000;
    const padX = 72;
    const fontSans = 'system-ui, -apple-system, "Segoe UI", Roboto, sans-serif';
    const profileColor = safeColor(state.profile.color, '#7db4ff');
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

    // 2. En-tête : badge profil, nom du joueur, "Bilan {year}", et wordmark VESPER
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

    const playerName = (state.profile.name || 'Joueur').trim() || 'Joueur';
    const initial = playerName.charAt(0).toUpperCase();
    ctx.fillStyle = '#0b0d11';
    ctx.font = `800 40px ${fontSans}`;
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
    ctx.fillText(`Bilan ${review.year}`, badgeCx + badgeR + 28, badgeCy + 34);

    // Wordmark VESPER à droite
    ctx.textAlign = 'right';
    ctx.fillStyle = 'rgba(255, 255, 255, 0.88)';
    ctx.font = `800 30px ${fontSans}`;
    ctx.fillText('V E S P E R', W - padX, badgeCy + 4);
    ctx.fillStyle = profileColor;
    ctx.fillRect(W - padX - 182, badgeCy + 18, 182, 3);
    ctx.restore();

    // Filet séparateur
    ctx.fillStyle = 'rgba(255, 255, 255, 0.09)';
    ctx.fillRect(padX, 194, W - padX * 2, 1);

    // 3. 4 tuiles KPI
    const kpis = [
      { label: 'TEMPS DE JEU', value: formatPlayed(review.total) },
      { label: 'JEUX', value: review.top.length.toLocaleString('fr-FR') },
      { label: 'PARTIES', value: review.count.toLocaleString('fr-FR') },
      { label: 'SUCCÈS', value: (review.trophies || 0).toLocaleString('fr-FR') }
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
      ctx.font = `800 ${fontSize}px ${fontSans}`;
      while (fontSize > 28 && ctx.measureText(kpi.value).width > kpiW - 52) {
        fontSize -= 4;
        ctx.font = `800 ${fontSize}px ${fontSans}`;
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
    ctx.fillText('LES PLUS JOUÉS', padX, 450);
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
      ctx.font = `800 16px ${fontSans}`;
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
    ctx.fillText(`Généré localement par Vesper · ${review.year}`, W / 2, H - 56);
    ctx.restore();

    let dataUrl;
    try {
      dataUrl = canvas.toDataURL('image/png');
    } catch (err) {
      showToast(`Impossible d’exporter l’image du bilan : ${err}`, true);
      return null;
    }

    if (hasTauri) {
      const savedPath = await invokeBackend('save_year_review_png', { year: review.year, dataUrl });
      showToast(`Bilan ${review.year} enregistré : ${savedPath}`, false, { kind: 'success' });
      return savedPath;
    }

    const link = document.createElement('a');
    link.href = dataUrl;
    link.download = `Vesper-Bilan-${review.year}.png`;
    document.body.appendChild(link);
    link.click();
    link.remove();
    showToast(`Bilan ${review.year} téléchargé (Vesper-Bilan-${review.year}.png)`, false, { kind: 'success' });
    return dataUrl;
  } catch (err) {
    showToast(`Impossible d’enregistrer le bilan : ${err}`, true);
    return null;
  } finally {
    exportingYearPng = false;
  }
}

export function openYear(year = new Date().getFullYear()) {
  const review = yearReview(year);
  state.year = { index: 0, review, pages: pagesOf(review) };
  renderYear();
}

export function closeYear() {
  state.year = null;
  const el = document.getElementById('yearReview');
  el.classList.remove('open');
  el.innerHTML = '';
}

function renderYear() {
  const { index, pages, review } = state.year;
  const page = pages[index];
  const el = document.getElementById('yearReview');
  el.classList.add('open');
  const hints = [['confirm', index === pages.length - 1 ? 'Terminer' : 'Continuer']];
  if (page.isCard) hints.push(['west', 'Enregistrer en PNG']);
  hints.push(['cancel', 'Fermer']);
  el.innerHTML = `
    ${page.image ? `<img class="year-back" src="${escapeHtml(page.image)}" alt="" />` : ''}
    <div class="year-bars">${pages.map((_, i) => `<i class="${i <= index ? 'done' : ''}"></i>`).join('')}</div>
    <button type="button" class="year-close-btn" id="btnYearClose" aria-label="Fermer le bilan">×</button>
    <div class="year-page">${page.html}</div>
    <footer>${padHintsHtml(hints)}</footer>`;
  const closeBtn = document.getElementById('btnYearClose');
  if (closeBtn) {
    closeBtn.onclick = (e) => {
      e.stopPropagation();
      closeYear();
    };
  }
  const exportBtn = document.getElementById('btnYearExport');
  if (exportBtn) {
    exportBtn.onclick = (e) => {
      e.stopPropagation();
      exportYearReviewPng(review);
    };
  }
  refreshGlyphs();
}

export function yearAction(action) {
  const { index, pages, review } = state.year;
  const page = pages[index];
  if (action === 'cancel') closeYear();
  else if (action === 'west' && page && page.isCard) {
    exportYearReviewPng(review);
  } else if (action === 'confirm' || action === 'right' || action === 'rb') {
    if (index < pages.length - 1) state.year.index += 1;
    else if (action === 'confirm') {
      closeYear();
      return;
    } else return;
    renderYear();
  } else if ((action === 'left' || action === 'lb') && index > 0) {
    state.year.index -= 1;
    renderYear();
  }
}
