/* Bilan de l'année : quelques pages plein écran, fabriquées avec ce qui est déjà sur le PC */
import { padHintsHtml } from './controller-help.js';
import { refreshGlyphs } from './feedback.js';
import { escapeHtml, formatPlayed, plural, safeColor } from './format.js';
import { avatarHtml } from './header.js';
import { allSessions } from './play-time.js';
import { OWNER, state } from './state.js';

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
    </div>`
  });
  return pages;
}

export function openYear(year = new Date().getFullYear()) {
  state.year = { index: 0, pages: pagesOf(yearReview(year)) };
  renderYear();
}

export function closeYear() {
  state.year = null;
  const el = document.getElementById('yearReview');
  el.classList.remove('open');
  el.innerHTML = '';
}

function renderYear() {
  const { index, pages } = state.year;
  const page = pages[index];
  const el = document.getElementById('yearReview');
  el.classList.add('open');
  el.innerHTML = `
    ${page.image ? `<img class="year-back" src="${escapeHtml(page.image)}" alt="" />` : ''}
    <div class="year-bars">${pages.map((_, i) => `<i class="${i <= index ? 'done' : ''}"></i>`).join('')}</div>
    <button type="button" class="year-close-btn" id="btnYearClose" aria-label="Fermer le bilan">×</button>
    <div class="year-page">${page.html}</div>
    <footer>${padHintsHtml([
      ['confirm', index === pages.length - 1 ? 'Terminer' : 'Continuer'],
      ['cancel', 'Fermer']
    ])}</footer>`;
  const closeBtn = document.getElementById('btnYearClose');
  if (closeBtn) {
    closeBtn.onclick = (e) => {
      e.stopPropagation();
      closeYear();
    };
  }
  refreshGlyphs();
}

export function yearAction(action) {
  const { index, pages } = state.year;
  if (action === 'cancel') closeYear();
  else if (action === 'confirm' || action === 'right' || action === 'rb') {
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
