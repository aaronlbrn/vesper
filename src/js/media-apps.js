/* Onglet Multimédia façon PS5 : YouTube TV, Stremio, Plex, Jellyfin, Twitch, Netflix, Crunchyroll */
import { invokeBackend } from './backend.js';
import { padHintsHtml, padLabels } from './controller-help.js';
import { refreshGlyphs, showToast } from './feedback.js';
import { escapeHtml, safeColor } from './format.js';
import { t } from './i18n.js';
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
  { id: 'youtube_tv', name: 'YouTube TV', tagline: 'Interface TV 10-foot navigable à la manette', accent: '#ff3b30', url: 'https://www.youtube.com/tv', default_url: 'https://www.youtube.com/tv', configurable_url: false, installed: false, launch_kind: 'web' },
  { id: 'stremio', name: 'Stremio', tagline: 'Films, séries et extensions en plein écran', accent: '#7b5bf5', url: 'https://web.stremio.com', default_url: 'https://web.stremio.com', configurable_url: false, installed: false, launch_kind: 'web' },
  { id: 'plex', name: 'Plex', tagline: 'Votre médiathèque cinéma à la maison', accent: '#e5a00d', url: 'https://app.plex.tv', default_url: 'https://app.plex.tv', configurable_url: true, installed: false, launch_kind: 'web' },
  { id: 'jellyfin', name: 'Jellyfin', tagline: 'Serveur média libre et local', accent: '#00a4dc', url: 'http://localhost:8096', default_url: 'http://localhost:8096', configurable_url: true, installed: false, launch_kind: 'web' },
  { id: 'twitch', name: 'Twitch', tagline: 'Streams en direct et rediffusions', accent: '#9146ff', url: 'https://www.twitch.tv', default_url: 'https://www.twitch.tv', configurable_url: false, installed: false, launch_kind: 'web' },
  { id: 'netflix', name: 'Netflix', tagline: 'Séries, films et documentaires', accent: '#e50914', url: 'https://www.netflix.com', default_url: 'https://www.netflix.com', configurable_url: false, installed: false, launch_kind: 'web' },
  { id: 'crunchyroll', name: 'Crunchyroll', tagline: 'Anime en simulcast et catalogue VOSTFR', accent: '#f47521', url: 'https://www.crunchyroll.com', default_url: 'https://www.crunchyroll.com', configurable_url: false, installed: false, launch_kind: 'web' }
];

const MEDIA_LOGOS = {
  youtube_tv:
    '<svg viewBox="0 0 24 24" fill="currentColor" aria-hidden="true"><path d="M21.6 7.2a2.7 2.7 0 0 0-1.9-1.9C18 4.8 12 4.8 12 4.8s-6 0-7.7.5A2.7 2.7 0 0 0 2.4 7.2 28 28 0 0 0 2 12a28 28 0 0 0 .4 4.8 2.7 2.7 0 0 0 1.9 1.9c1.7.5 7.7.5 7.7.5s6 0 7.7-.5a2.7 2.7 0 0 0 1.9-1.9A28 28 0 0 0 22 12a28 28 0 0 0-.4-4.8ZM10 15.2V8.8L15.4 12 10 15.2Z"/></svg>',
  stremio:
    '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linejoin="round" aria-hidden="true"><polygon points="12 2.5 21.5 12 12 21.5 2.5 12 12 2.5"/><polygon points="10 8.5 16 12 10 15.5 10 8.5" fill="currentColor" stroke="none"/></svg>',
  plex:
    '<svg viewBox="0 0 24 24" fill="currentColor" aria-hidden="true"><path d="M7.5 4h4.4l5.6 8-5.6 8H7.5l5.6-8-5.6-8Z"/></svg>',
  jellyfin:
    '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linejoin="round" aria-hidden="true"><path d="M12 3.5c-2.6 0-7.6 9.8-6.4 13.2 1.2 3.4 11.6 3.4 12.8 0C19.6 13.3 14.6 3.5 12 3.5Z"/><path d="M12 9.2c-1.1 0-3.2 4.1-2.7 5.5.5 1.4 4.9 1.4 5.4 0 .5-1.4-1.6-5.5-2.7-5.5Z" fill="currentColor" stroke="none"/></svg>',
  twitch:
    '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linejoin="round" aria-hidden="true"><path d="M4.5 3.5h15v10.5l-4 4h-3.5l-2.5 2.5V18H4.5V3.5Z"/><path d="M10.5 8v4.5M14.5 8v4.5" stroke-linecap="round"/></svg>',
  netflix:
    '<svg viewBox="0 0 24 24" fill="currentColor" aria-hidden="true"><path d="M6.5 3.5h3.2l4.6 11.8V3.5h3.2v17h-3.1L9.7 8.5v12H6.5v-17Z"/></svg>',
  crunchyroll:
    '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" aria-hidden="true"><circle cx="12" cy="12" r="8.5"/><circle cx="13.5" cy="12" r="4.2" fill="currentColor" stroke="none"/><circle cx="15.2" cy="10.4" r="1.4" fill="#101218" stroke="none"/></svg>'
};

export function getMediaApps() {
  if (!state.mediaApps || !state.mediaApps.list || !state.mediaApps.list.length) {
    return DEFAULT_MEDIA_APPS;
  }
  return state.mediaApps.list;
}

export async function loadMediaApps() {
  if (!state.mediaApps) {
    state.mediaApps = { loaded: false, index: 0, list: DEFAULT_MEDIA_APPS };
  }
  if (!hasTauri) {
    state.mediaApps.loaded = true;
    return;
  }
  try {
    const list = await invokeBackend('media_apps_list');
    if (Array.isArray(list) && list.length) {
      state.mediaApps.list = list;
      state.mediaApps.loaded = true;
      if (state.screen === 'media') renderMediaStage();
    }
  } catch (_) {}
}

export function renderMediaStage() {
  const stage = document.getElementById('mediaStage');
  if (!stage) return;
  const active = state.screen === 'media';
  stage.hidden = !active;
  if (!active) return;

  if (!state.mediaApps) state.mediaApps = { loaded: false, index: 0, list: DEFAULT_MEDIA_APPS };
  const apps = getMediaApps();
  state.mediaApps.index = Math.max(0, Math.min(state.mediaApps.index || 0, apps.length - 1));
  const current = apps[state.mediaApps.index];
  const inCards = state.zone === 'cards';
  const currentTagline = MEDIA_TAGLINE_KEYS[current.id] ? t(MEDIA_TAGLINE_KEYS[current.id]) : current.tagline || '';

  stage.innerHTML = `
    <div class="media-hero" style="--media-accent:${escapeHtml(safeColor(current.accent))}">
      <div class="media-hero-icon">${MEDIA_LOGOS[current.id] || ''}</div>
      <div class="media-hero-copy">
        <span class="media-hero-eyebrow">${escapeHtml(current.installed ? t('media.eyebrow_installed') : t('media.eyebrow_web'))}</span>
        <h1 class="media-hero-title">${escapeHtml(current.name)}</h1>
        <p class="media-hero-tagline">${escapeHtml(currentTagline)}</p>
        <div class="media-hero-actions">
          <button type="button" class="btn-play" id="btnLaunchMediaApp">
            <span class="pad-glyph" data-pad-btn="confirm" data-pad-theme="on-light"></span>
            <span>${escapeHtml(t('media.open_app', { name: current.name }))}</span>
          </button>
          ${
            current.configurable_url
              ? `<button type="button" class="btn-secondary" id="btnConfigMediaUrl">
                   <span class="pad-glyph" data-pad-btn="north"></span>
                   <span>${escapeHtml(t('media.server_url'))}</span>
                 </button>`
              : ''
          }
        </div>
      </div>
    </div>
    <div class="media-grid" role="listbox" aria-label="${escapeHtml(t('media.grid_aria'))}">
      ${apps
        .map((app, idx) => {
          const selected = inCards && idx === state.mediaApps.index;
          return `<button type="button" class="media-card ${selected ? 'selected' : ''}" data-media-idx="${idx}" role="option" aria-selected="${selected}" style="--media-accent:${escapeHtml(safeColor(app.accent))}">
            <span class="media-card-badge">${escapeHtml(app.installed ? t('media.badge_app') : t('media.badge_tv'))}</span>
            <span class="media-card-logo">${MEDIA_LOGOS[app.id] || ''}</span>
            <strong class="media-card-name">${escapeHtml(app.name)}</strong>
            <small class="media-card-sub">${escapeHtml(app.installed ? t('media.sub_installed') : t('media.sub_web'))}</small>
          </button>`;
        })
        .join('')}
    </div>
    <div class="media-hints">${padHintsHtml([
      ['confirm', t('quick.card.open')],
      ...(current.configurable_url ? [['north', t('media.server_url_short')]] : []),
      ['guide', t('quick.title')],
      ['cancel', t('nav.games')]
    ])}</div>
  `;

  refreshGlyphs();

  const launchBtn = document.getElementById('btnLaunchMediaApp');
  if (launchBtn) launchBtn.onclick = () => launchSelectedMediaApp();
  const cfgBtn = document.getElementById('btnConfigMediaUrl');
  if (cfgBtn) cfgBtn.onclick = () => configureSelectedMediaUrl();
  stage.querySelectorAll('[data-media-idx]').forEach((card) => {
    card.onclick = () => {
      const idx = Number(card.getAttribute('data-media-idx'));
      const already = state.mediaApps.index === idx && state.zone === 'cards';
      state.zone = 'cards';
      state.mediaApps.index = idx;
      renderMediaStage();
      if (already) launchSelectedMediaApp();
    };
  });
}

export function moveMediaSelection(direction) {
  const apps = getMediaApps();
  if (!apps.length) return;
  const idx = state.mediaApps.index || 0;
  if (direction === 'left') {
    state.mediaApps.index = (idx - 1 + apps.length) % apps.length;
    renderMediaStage();
  } else if (direction === 'right') {
    state.mediaApps.index = (idx + 1) % apps.length;
    renderMediaStage();
  } else if (direction === 'up') {
    state.zone = 'header';
    state.headerIndex = 2;
  } else if (direction === 'down') {
    state.mediaApps.index = Math.min(apps.length - 1, idx + 4);
    renderMediaStage();
  }
}

export async function launchSelectedMediaApp() {
  const apps = getMediaApps();
  const app = apps[state.mediaApps.index || 0];
  if (!app) return;
  if (!hasTauri) {
    showToast(t('media.preview_open', { name: app.name }));
    return;
  }
  try {
    const name = await invokeBackend('launch_media_app', { appId: app.id });
    showToast(
      state.usingPad
        ? t('media.opened_pad', { name, guide: padLabels().guide })
        : t('media.opened', { name })
    );
  } catch (err) {
    showToast(String(err), true);
  }
}

export async function configureSelectedMediaUrl() {
  const apps = getMediaApps();
  const app = apps[state.mediaApps.index || 0];
  if (!app || !app.configurable_url) return;
  const current = app.url || app.default_url;
  const input = window.prompt(t('media.prompt_url', { name: app.name, defaultUrl: app.default_url }), current);
  if (input === null) return;
  if (!hasTauri) {
    app.url = input.trim() || app.default_url;
    showToast(t('media.url_updated', { name: app.name }));
    renderMediaStage();
    return;
  }
  try {
    const list = await invokeBackend('save_media_app_url', { appId: app.id, url: input.trim() });
    if (Array.isArray(list)) state.mediaApps.list = list;
    showToast(t('media.url_saved', { name: app.name }));
    renderMediaStage();
  } catch (err) {
    showToast(String(err), true);
  }
}
