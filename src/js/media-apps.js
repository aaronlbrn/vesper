/* Onglet Multimédia façon PS5 : YouTube TV, Stremio, Plex, Jellyfin, Twitch, Netflix, Crunchyroll */
import { applyGameAmbilight } from './ambilight.js';
import { arrangeButtonsHtml, arrangeHints, inOrder } from './arrange.js';
import { invokeBackend } from './backend.js';
import { closeKeyboard, openKeyboardFor, padLabels } from './controller-help.js';
import { refreshGlyphs, showToast } from './feedback.js';
import { escapeHtml, safeColor } from './format.js';
import { renderHeader } from './header.js';
import { placeCards, renderStageHints, scrollRail, showBackdrop } from './home.js';
import { t } from './i18n.js';
import { mediaBackdrop, mediaPoster } from './media-art.js';
import { hasTauri, state } from './state.js';

const MEDIA_TAGLINE_KEYS = {
  youtube_tv: 'media.tagline.youtube_tv',
  stremio: 'media.tagline.stremio',
  plex: 'media.tagline.plex',
  jellyfin: 'media.tagline.jellyfin',
  twitch: 'media.tagline.twitch',
  netflix: 'media.tagline.netflix',
  crunchyroll: 'media.tagline.crunchyroll'
};

const DEFAULT_MEDIA_APPS = [
  { id: 'youtube_tv', name: 'YouTube TV', tagline: 'YouTube comme sur une télé', accent: '#ff3b30', url: 'https://www.youtube.com/tv', default_url: 'https://www.youtube.com/tv', configurable_url: false, installed: false, launch_kind: 'web', control: 'remote' },
  { id: 'stremio', name: 'Stremio', tagline: 'Films, séries et extensions en plein écran', accent: '#7b5bf5', url: 'https://web.stremio.com', default_url: 'https://web.stremio.com', configurable_url: false, installed: false, launch_kind: 'web', control: 'mouse' },
  { id: 'plex', name: 'Plex', tagline: 'Votre médiathèque cinéma à la maison', accent: '#e5a00d', url: 'https://app.plex.tv', default_url: 'https://app.plex.tv', configurable_url: true, installed: false, launch_kind: 'web', control: 'mouse' },
  { id: 'jellyfin', name: 'Jellyfin', tagline: 'Serveur média libre et local', accent: '#00a4dc', url: 'http://localhost:8096', default_url: 'http://localhost:8096', configurable_url: true, installed: false, launch_kind: 'web', control: 'mouse' },
  { id: 'twitch', name: 'Twitch', tagline: 'Streams en direct et rediffusions', accent: '#9146ff', url: 'https://www.twitch.tv', default_url: 'https://www.twitch.tv', configurable_url: false, installed: false, launch_kind: 'web', control: 'mouse' },
  { id: 'netflix', name: 'Netflix', tagline: 'Séries, films et documentaires', accent: '#e50914', url: 'https://www.netflix.com', default_url: 'https://www.netflix.com', configurable_url: false, installed: false, launch_kind: 'web', control: 'mouse' },
  { id: 'crunchyroll', name: 'Crunchyroll', tagline: 'Anime en simulcast et catalogue VOSTFR', accent: '#f47521', url: 'https://www.crunchyroll.com', default_url: 'https://www.crunchyroll.com', configurable_url: false, installed: false, launch_kind: 'web', control: 'mouse' }
];

const CONTROL_KEYS = { remote: 'media.control.remote', mouse: 'media.control.mouse', app: 'media.control.app' };

export function getMediaApps() {
  return inOrder(state.mediaApps.list.length ? state.mediaApps.list : DEFAULT_MEDIA_APPS, state.layout.orders.media);
}

const chosenApp = () => getMediaApps()[state.mediaApps.index];

/** Relu à chaque visite : une application a pu être installée entre-temps */
export async function loadMediaApps() {
  if (!hasTauri) return;
  try {
    state.mediaApps.list = (await invokeBackend('media_apps_list')) || [];
    renderMediaStage();
  } catch (_) {
    // Déjà dans le journal : la liste de départ suffit
  }
}

// Les jaquettes ne sont redessinées que si la liste change : sinon, l'agrandissement ne serait pas animé
function renderPosters(rail, apps) {
  const key = apps.map((app) => app.id).join('|');
  const cards = [...rail.querySelectorAll('.poster')];
  const moved = apps.map((app) => cards.find((card) => card.dataset.app === app.id));
  if (rail.dataset.apps !== key && cards.length === apps.length && moved.every(Boolean)) {
    rail.dataset.apps = key;
    placeCards(rail, moved);
    moved.forEach((card, idx) => (card.dataset.mediaIdx = idx));
  } else if (rail.dataset.apps !== key) {
    rail.dataset.apps = key;
    rail.innerHTML = apps
      .map(
        (app, idx) =>
          `<button type="button" class="poster media-poster" data-media-idx="${idx}" data-app="${escapeHtml(app.id)}" role="option" aria-selected="false" tabindex="-1"><img class="poster-img" src="${escapeHtml(mediaPoster({ id: app.id, accent: safeColor(app.accent) }))}" alt="" decoding="async" /><span class="poster-name">${escapeHtml(app.name)}</span></button>`
      )
      .join('');
  }
  rail.querySelectorAll('.poster').forEach((card, idx) => {
    const selected = idx === state.mediaApps.index;
    card.classList.toggle('selected', selected);
    card.setAttribute('aria-selected', String(selected));
  });
}

export function renderMediaStage() {
  const stage = document.getElementById('mediaStage');
  const media = state.mediaApps;
  stage.hidden = state.screen !== 'media';
  if (stage.hidden) {
    media.editing = false;
    return;
  }
  // Redessiner le champ perdrait ce qui est en train d'être tapé
  if (media.editing && document.getElementById('mediaUrl')) return;

  const apps = getMediaApps();
  media.index = Math.max(0, Math.min(media.index, apps.length - 1));
  const current = chosenApp();
  const look = { id: current.id, accent: safeColor(current.accent) };
  stage.classList.toggle('editing', media.editing);
  const rail = document.getElementById('mediaRail');
  renderPosters(rail, apps);
  scrollRail(rail, media.index);
  showBackdrop(mediaBackdrop(look));
  applyGameAmbilight({ id: `media:${current.id}`, cover_data_url: mediaPoster(look) });

  const tagline = MEDIA_TAGLINE_KEYS[current.id] ? t(MEDIA_TAGLINE_KEYS[current.id]) : current.tagline || '';
  const control = t(CONTROL_KEYS[current.control] || CONTROL_KEYS.app);
  const actions = state.arrange
    ? arrangeButtonsHtml()
    : media.editing
    ? `<input type="text" id="mediaUrl" class="library-search media-url" value="${escapeHtml(current.url || current.default_url)}" placeholder="${escapeHtml(current.default_url)}" aria-label="${escapeHtml(t('media.url_aria', { name: current.name }))}" autocomplete="off" spellcheck="false" />
       <button type="button" class="btn-play" id="btnSaveMediaUrl">${escapeHtml(t('media.url_save'))}</button>
       <button type="button" class="btn-secondary" id="btnCancelMediaUrl">${escapeHtml(t('common.cancel'))}</button>`
    : `<button type="button" class="btn-play" id="btnLaunchMediaApp">
         <span class="pad-glyph" data-pad-btn="confirm" data-pad-theme="on-light"></span>
         <span>${escapeHtml(t('quick.card.open'))}</span>
       </button>
       ${
         current.configurable_url
           ? `<button type="button" class="btn-secondary" id="btnConfigMediaUrl">
                <span class="pad-glyph" data-pad-btn="north"></span>
                <span>${escapeHtml(t('media.server_url'))}</span>
              </button>`
           : ''
       }`;
  document.getElementById('mediaHero').innerHTML = `
    <div class="hero-main">
      <h1 class="hero-title">${escapeHtml(current.name)}</h1>
      <p class="hero-meta"><span>${escapeHtml(tagline)}</span><span class="media-control">${escapeHtml(control)}</span></p>
      <div class="hero-actions">${actions}</div>
    </div>`;
  refreshGlyphs();

  const on = (id, run) => {
    const el = document.getElementById(id);
    if (el) el.onclick = run;
  };
  on('btnLaunchMediaApp', launchMediaApp);
  on('btnConfigMediaUrl', editMediaUrl);
  on('btnSaveMediaUrl', saveMediaUrl);
  on('btnCancelMediaUrl', stopEditing);
  rail.onclick = (e) => {
    const card = e.target.closest('.poster');
    if (!card) return;
    const idx = Number(card.dataset.mediaIdx);
    const already = media.index === idx && state.zone === 'cards' && !media.editing;
    state.zone = 'cards';
    media.editing = false;
    renderHeader();
    showApp(idx);
    if (already) launchMediaApp();
  };
}

function showApp(index) {
  state.mediaApps.index = index;
  document.getElementById('mediaHero').innerHTML = '';
  renderMediaStage();
  renderStageHints();
}

/** Une seule rangée. Renvoie false vers le haut : le choix passe à l'en-tête */
export function moveMediaSelection(direction) {
  if (direction === 'up') return false;
  const { index } = state.mediaApps;
  const next = index + (direction === 'right') - (direction === 'left');
  if (next !== index && next >= 0 && next < getMediaApps().length) showApp(next);
  return true;
}

export function mediaHints() {
  if (state.arrange) return arrangeHints();
  const current = chosenApp();
  return [
    ['confirm', t('quick.card.open')],
    ['confirm', t('arrange.hold')],
    ...(current && current.configurable_url ? [['north', t('media.server_url_short')]] : []),
    ['cancel', t('nav.games')],
    ['menu', t('header.settings')]
  ];
}

export async function launchMediaApp() {
  const app = chosenApp();
  if (state.mediaApps.editing || !app) return;
  if (!hasTauri) {
    showToast(t('media.preview_open', { name: app.name }));
    return;
  }
  try {
    const name = await invokeBackend('launch_media_app', { appId: app.id });
    showToast(state.usingPad ? t('media.opened_pad', { name, guide: padLabels().guide }) : t('media.opened', { name }), false, { kind: 'info' });
  } catch (err) {
    showToast(String(err), true);
  }
}

function stopEditing() {
  state.mediaApps.editing = false;
  if (window.VesperKeyboard.isOpen()) closeKeyboard();
  showApp(state.mediaApps.index);
}

/** Adresse du serveur Plex ou Jellyfin */
export function editMediaUrl() {
  const app = chosenApp();
  if (!app || !app.configurable_url || state.mediaApps.editing) return;
  state.mediaApps.editing = true;
  showApp(state.mediaApps.index);
  const input = document.getElementById('mediaUrl');
  input.addEventListener('keydown', (e) => {
    if (e.key !== 'Enter' && e.key !== 'Escape') return;
    e.preventDefault();
    e.stopPropagation();
    if (e.key === 'Enter') saveMediaUrl();
    else stopEditing();
  });
  if (state.usingPad) openKeyboardFor(input, { onConfirm: saveMediaUrl, onClose: stopEditing });
  else {
    input.focus();
    input.select();
  }
}

async function saveMediaUrl() {
  const app = chosenApp();
  const url = document.getElementById('mediaUrl').value.trim();
  try {
    if (hasTauri) state.mediaApps.list = (await invokeBackend('save_media_app_url', { appId: app.id, url })) || [];
    else app.url = url || app.default_url;
    showToast(t('media.url_saved', { name: app.name }), false, { kind: 'success' });
    stopEditing();
  } catch (err) {
    showToast(String(err), true);
  }
}
