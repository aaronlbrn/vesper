/* Onglet Multimédia façon PS5 : YouTube TV, Stremio, Plex, Jellyfin, Twitch, Netflix, Disney+, Prime Video, Canal+… et vos sites */
import { applyGameAmbilight } from './ambilight.js';
import { arrangeButtonsHtml, arrangeHints, inOrder, saveLayout } from './arrange.js';
import { invokeBackend } from './backend.js';
import { openConfirmModal } from './confirm.js';
import { closeKeyboard, openKeyboardFor } from './controller-help.js';
import { refreshGlyphs, showToast } from './feedback.js';
import { escapeHtml, safeColor } from './format.js';
import { renderHeader } from './header.js';
import { placeCards, renderStageHints, scrollRail, showBackdrop } from './home.js';
import { t } from './i18n.js';
import { launchApp } from './launch.js';
import { mediaBackdrop, mediaPoster } from './media-art.js';
import { ownPicture, pickCover } from './picture.js';
import { hasTauri, state } from './state.js';
import type { Drawn, MediaAppItem } from './backend-types.js';

const MEDIA_TAGLINE_KEYS: Record<string, string> = {
  youtube_tv: 'media.tagline.youtube_tv',
  stremio: 'media.tagline.stremio',
  plex: 'media.tagline.plex',
  jellyfin: 'media.tagline.jellyfin',
  twitch: 'media.tagline.twitch',
  netflix: 'media.tagline.netflix',
  crunchyroll: 'media.tagline.crunchyroll',
  disney_plus: 'media.tagline.disney_plus',
  prime_video: 'media.tagline.prime_video',
  canal_plus: 'media.tagline.canal_plus'
};

const DEFAULT_MEDIA_APPS = [
  { id: 'youtube_tv', name: 'YouTube TV', tagline: 'YouTube comme sur une télé', accent: '#ff3b30', url: 'https://www.youtube.com/tv', default_url: 'https://www.youtube.com/tv', configurable_url: false, installed: false, launch_kind: 'web', control: 'remote' },
  { id: 'stremio', name: 'Stremio', tagline: 'Films, séries et extensions en plein écran', accent: '#7b5bf5', url: 'https://web.stremio.com', default_url: 'https://web.stremio.com', configurable_url: false, installed: false, launch_kind: 'web', control: 'mouse' },
  { id: 'plex', name: 'Plex', tagline: 'Votre médiathèque cinéma à la maison', accent: '#e5a00d', url: 'https://app.plex.tv', default_url: 'https://app.plex.tv', configurable_url: true, installed: false, launch_kind: 'web', control: 'mouse' },
  { id: 'jellyfin', name: 'Jellyfin', tagline: 'Serveur média libre et local', accent: '#00a4dc', url: 'http://localhost:8096', default_url: 'http://localhost:8096', configurable_url: true, installed: false, launch_kind: 'web', control: 'mouse' },
  { id: 'twitch', name: 'Twitch', tagline: 'Streams en direct et rediffusions', accent: '#9146ff', url: 'https://www.twitch.tv', default_url: 'https://www.twitch.tv', configurable_url: false, installed: false, launch_kind: 'web', control: 'mouse' },
  { id: 'netflix', name: 'Netflix', tagline: 'Séries, films et documentaires', accent: '#e50914', url: 'https://www.netflix.com', default_url: 'https://www.netflix.com', configurable_url: false, installed: false, launch_kind: 'web', control: 'mouse' },
  { id: 'crunchyroll', name: 'Crunchyroll', tagline: 'Anime en simulcast et catalogue VOSTFR', accent: '#f47521', url: 'https://www.crunchyroll.com', default_url: 'https://www.crunchyroll.com', configurable_url: false, installed: false, launch_kind: 'web', control: 'mouse' },
  { id: 'disney_plus', name: 'Disney+', tagline: 'Disney, Pixar, Marvel et Star Wars', accent: '#1a6dff', url: 'https://www.disneyplus.com', default_url: 'https://www.disneyplus.com', configurable_url: false, installed: false, launch_kind: 'web', control: 'mouse' },
  { id: 'prime_video', name: 'Prime Video', tagline: 'Films, séries et sport avec Prime', accent: '#1399ff', url: 'https://www.primevideo.com', default_url: 'https://www.primevideo.com', configurable_url: false, installed: false, launch_kind: 'web', control: 'mouse' },
  { id: 'canal_plus', name: 'Canal+', tagline: 'Chaînes en direct, films, séries et sport', accent: '#d8d8d8', url: 'https://www.canalplus.com', default_url: 'https://www.canalplus.com', configurable_url: false, installed: false, launch_kind: 'web', control: 'mouse' }
] as MediaAppItem[];

const CONTROL_KEYS: Record<string, string> = { remote: 'media.control.remote', mouse: 'media.control.mouse', app: 'media.control.app' };

const isHidden = (app: MediaAppItem) => state.layout.hidden_media.includes(app.id);
const allApps = () => inOrder(state.mediaApps.list.length ? state.mediaApps.list : DEFAULT_MEDIA_APPS, state.layout.orders.media);

/** Celles qu'on voit et qu'on range */
export const getMediaApps = () => allApps().filter((app) => !isHidden(app));

// La dernière case : ajouter un site, et retrouver les applications masquées
const ADD = { id: '+', accent: '#2f56cc' } as MediaAppItem;

const railItems = () => [...getMediaApps(), ...(state.mediaApps.showHidden ? allApps().filter(isHidden) : []), ADD];
const chosenApp = () => railItems()[state.mediaApps.index] || ADD; // la liste a pu raccourcir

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
function renderPosters(rail: HTMLElement, apps: MediaAppItem[]) {
  const keyOf = (app: MediaAppItem) => `${app.id} ${app.name || ''} ${app.image || ''}`;
  const key = apps.map(keyOf).join('|');
  const cards = [...rail.querySelectorAll<HTMLElement>('.poster')];
  const moved = apps.map((app) => cards.find((card) => card.dataset.app === keyOf(app)));
  if (rail.dataset.apps !== key && cards.length === apps.length && moved.every(Boolean)) {
    rail.dataset.apps = key;
    placeCards(rail, moved as HTMLElement[]);
    moved.forEach((card, idx) => (card!.dataset.mediaIdx = String(idx)));
  } else if (rail.dataset.apps !== key) {
    rail.dataset.apps = key;
    rail.innerHTML = apps
      .map((app, idx) => {
        const attrs = `data-media-idx="${idx}" data-app="${escapeHtml(keyOf(app))}" role="option" aria-selected="false" tabindex="-1"`;
        if (app === ADD) {
          return `<button type="button" class="poster poster-see-all media-add" ${attrs}><span class="see-all-count" aria-hidden="true">+</span><span class="see-all-label">${escapeHtml(t('header.add'))}</span></button>`;
        }
        return `<button type="button" class="poster media-poster" ${attrs}><img class="poster-img" src="${escapeHtml(posterOf(app))}" alt="" decoding="async" /><span class="poster-name">${escapeHtml(app.name)}</span></button>`;
      })
      .join('');
  }
  rail.querySelectorAll<HTMLElement>('.poster').forEach((card, idx) => {
    card.classList.toggle('is-hidden', apps[idx] !== ADD && isHidden(apps[idx]));
    const selected = idx === state.mediaApps.index;
    card.classList.toggle('selected', selected);
    card.setAttribute('aria-selected', String(selected));
  });
}

// Un site ajouté n'a pas de logo : l'initiale de son nom le remplace, ou l'image que vous lui donnez
const lookOf = (app: MediaAppItem) => ({ id: app.id, accent: safeColor(app.accent), letter: app.custom ? [...app.name][0].toUpperCase() : '' });
const posterOf = (app: MediaAppItem) => (app.image ? ownPicture(app.image) : mediaPoster(lookOf(app)));
const backdropOf = (app: MediaAppItem) => (app.image ? ownPicture(app.image, true) : mediaBackdrop(lookOf(app)));

const button = (id: string, glyph: string, label: string, main?: boolean) =>
  `<button type="button" class="${main ? 'btn-play' : 'btn-secondary'}" id="${id}"><span class="pad-glyph" data-pad-btn="${glyph}"${main ? ' data-pad-theme="on-light"' : ''}></span><span>${escapeHtml(label)}</span></button>`;

const field = (id: string, value: string, placeholder: string, label: string) =>
  `<input type="text" id="${id}" class="library-search ${id === 'mediaName' ? 'media-name' : 'media-url'}" value="${escapeHtml(value)}" placeholder="${escapeHtml(placeholder)}" aria-label="${escapeHtml(label)}"${id === 'mediaName' ? ' maxlength="60"' : ' inputmode="url"'} autocomplete="off" spellcheck="false" />`;

// L'image du site en train d'être modifié : null si elle ne change pas, '' si on la retire
let draft: Drawn | '' | null = null;
let asked = false; // une adresse refusée ne repose pas les questions
let onDiscord: boolean | null = null; // « Afficher sur Discord » : null si on n'y a pas touché

const pictureOf = (app: MediaAppItem) => (draft === null ? (app.image ? ownPicture(app.image) : '') : draft && `data:image/webp;base64,${draft.poster}`);

function pictureHtml(app: MediaAppItem) {
  const src = pictureOf(app);
  return `<button type="button" class="btn-secondary" id="btnMediaPicture">${src ? `<img src="${escapeHtml(src)}" alt="" />` : ''}<span>${escapeHtml(t(src ? 'media.picture_change' : 'media.picture_choose'))}</span></button>${
    src ? `<button type="button" class="btn-secondary" id="btnMediaNoPicture">${escapeHtml(t('media.picture_remove'))}</button>` : ''
  }`;
}

function renderPicture() {
  const place = document.getElementById('mediaPicture');
  if (!place) return;
  place.innerHTML = pictureHtml(chosenApp());
  (document.getElementById('btnMediaPicture') as HTMLButtonElement).onclick = choosePicture;
  const remove = (document.getElementById('btnMediaNoPicture') as HTMLButtonElement | null);
  if (remove) remove.onclick = () => ((draft = ''), renderPicture());
}

const isOnDiscord = (app: MediaAppItem) => onDiscord ?? Boolean(app.on_discord);

/** Rien à proposer quand Vesper n'envoie rien à Discord */
const discordHtml = (app: MediaAppItem) =>
  state.globalProfile.discord_rpc_enabled
    ? `<button type="button" class="btn-secondary media-discord" id="btnMediaDiscord" role="switch" aria-checked="${isOnDiscord(app)}"><span>${escapeHtml(t('settings.discord_rpc'))}</span><span class="switch"></span></button>`
    : '';

function toggleDiscord() {
  onDiscord = !isOnDiscord(chosenApp());
  document.getElementById('btnMediaDiscord')!.setAttribute('aria-checked', String(onDiscord));
}

async function choosePicture() {
  try {
    draft = (await pickCover()) || draft;
  } catch (err) {
    showToast(String(err), true);
  }
  renderPicture();
}

const typedName = () =>
  (document.getElementById('mediaName') as HTMLInputElement).value.trim() || siteName((document.getElementById('mediaUrl') as HTMLInputElement).value.trim());

/** À la manette, le clavier à l'écran couvre les boutons : l'image, puis Discord, se demandent juste après le nom */
function askPicture() {
  if (asked) return save();
  asked = true;
  const has = Boolean(pictureOf(chosenApp()));
  openConfirmModal({
    title: t('media.picture_title', { name: typedName() }),
    message: t('media.picture_note'),
    confirmLabel: t(has ? 'media.picture_change' : 'media.picture_choose'),
    cancelLabel: t(has ? 'media.picture_keep' : 'media.picture_none'),
    isSafe: true,
    onConfirm: async () => {
      await choosePicture();
      await askDiscord();
    },
    onCancel: askDiscord
  });
}

/** Un site reste caché tant qu'on ne dit pas oui. Annuler ne change jamais rien */
function askDiscord() {
  if (onDiscord !== null || !state.globalProfile.discord_rpc_enabled) return save();
  const shown = isOnDiscord(chosenApp());
  openConfirmModal({
    title: t('media.discord_title', { name: typedName() }),
    message: t('media.discord_note'),
    confirmLabel: t(shown ? 'media.discord_stop' : 'pass.show'),
    cancelLabel: t(shown ? 'media.discord_keep' : 'media.discord_no'),
    isSafe: true,
    onConfirm: () => {
      onDiscord = !shown;
      return save();
    },
    onCancel: save
  });
}

/** Titre, ligne du dessous et boutons de ce qui est choisi */
function heroOf(app: MediaAppItem) {
  const { editing } = state.mediaApps;
  const form = (fields: string) => `${fields}
    <button type="button" class="btn-play" id="btnSaveMediaUrl">${escapeHtml(t('media.url_save'))}</button>
    <button type="button" class="btn-secondary" id="btnCancelMediaUrl">${escapeHtml(t('common.cancel'))}</button>`;
  const siteForm = ({ url = '', name = '' }) =>
    form(
      field('mediaUrl', url, 'arte.tv', t('media.site_url')) +
        field('mediaName', name, t('profile.name'), t('media.site_name')) +
        `<span class="media-picture" id="mediaPicture">${pictureHtml(app)}</span>` +
        discordHtml(app)
    );

  if (app === ADD) {
    const count = allApps().filter(isHidden).length;
    return {
      title: t('media.add_site'),
      meta: [t('media.add_site_note')],
      actions: editing
        ? siteForm({})
        : button('btnMediaMain', 'confirm', t('header.add'), true) +
          (count && !state.mediaApps.showHidden ? button('btnMediaNorth', 'north', t('media.hidden_apps', { count })) : '')
    };
  }
  const tagline = MEDIA_TAGLINE_KEYS[app.id] ? t(MEDIA_TAGLINE_KEYS[app.id]) : app.tagline || '';
  const control = t(CONTROL_KEYS[app.control] || CONTROL_KEYS.app);
  if (isHidden(app)) {
    return { title: app.name, meta: [t('media.hidden')], actions: button('btnMediaMain', 'confirm', t('pass.show'), true) };
  }
  const missing = Boolean(app.needs_chrome) && !state.arrange;
  let actions =
    button('btnMediaMain', 'confirm', t(missing ? 'media.get_chrome' : 'quick.card.open'), true) +
    (app.custom || app.configurable_url ? button('btnMediaNorth', 'north', t(app.custom ? 'media.edit' : 'media.server_url')) : '') +
    button('btnMediaWest', 'west', t(app.custom ? 'library.folders.remove_btn' : 'home.batch.hide'));
  if (state.arrange) actions = arrangeButtonsHtml();
  else if (editing) {
    actions = app.custom ? siteForm(app) : form(field('mediaUrl', app.url || app.default_url, app.default_url, t('media.url_aria', { name: app.name })));
  }
  return { title: app.name, meta: missing ? [t('media.needs_chrome')] : [tagline, control], actions };
}

export function renderMediaStage() {
  const stage = document.getElementById('mediaStage');
  const media = state.mediaApps;
  stage!.hidden = state.screen !== 'media';
  if (stage!.hidden) {
    media.editing = false;
    media.showHidden = false;
    return;
  }
  // Redessiner le champ perdrait ce qui est en train d'être tapé
  if (media.editing && (document.getElementById('mediaUrl') as HTMLInputElement | null)) return;

  const apps = railItems();
  media.index = Math.max(0, Math.min(media.index, apps.length - 1));
  const current = chosenApp();
  stage!.classList.toggle('editing', media.editing);
  const rail = document.getElementById('mediaRail');
  renderPosters(rail!, apps);
  scrollRail(rail!, media.index);
  showBackdrop(backdropOf(current));
  applyGameAmbilight({ id: `media:${current.id}`, cover_data_url: posterOf(current) });

  const { title, meta, actions } = heroOf(current);
  document.getElementById('mediaHero')!.innerHTML = `
    <div class="hero-main">
      <h1 class="hero-title">${escapeHtml(title)}</h1>
      <p class="hero-meta">${meta.map((text, i) => `<span${i ? ' class="media-control"' : ''}>${escapeHtml(text)}</span>`).join('')}</p>
      <div class="hero-actions">${actions}</div>
    </div>`;
  refreshGlyphs();

  const on = (id: string, run: () => unknown) => {
    const el = document.getElementById(id);
    if (el) el.onclick = run;
  };
  on('btnMediaMain', launchMediaApp);
  on('btnMediaNorth', mediaNorth);
  on('btnMediaWest', mediaWest);
  on('btnSaveMediaUrl', save);
  on('btnCancelMediaUrl', stopEditing);
  on('btnMediaDiscord', toggleDiscord);
  rail!.onclick = (e) => {
    const card = (e.target as HTMLElement).closest<HTMLElement>('.poster');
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

function showApp(index: number) {
  state.mediaApps.index = index;
  document.getElementById('mediaHero')!.innerHTML = '';
  renderMediaStage();
  renderStageHints();
}

/** Celle que le doigt a trouvée. La case Ajouter compte aussi */
export function chooseMediaApp(index: number) {
  if (index !== state.mediaApps.index && index >= 0 && index < railItems().length) showApp(index);
}

/** Une seule rangée. Renvoie false vers le haut : le choix passe à l'en-tête */
export function moveMediaSelection(direction: string) {
  if (direction === 'up') return false;
  const { index } = state.mediaApps;
  const next = index + Number(direction === 'right') - Number(direction === 'left');
  if (next !== index && next >= 0 && next < railItems().length) showApp(next);
  return true;
}

export function mediaHints() {
  if (state.arrange) return arrangeHints();
  const current = chosenApp();
  return [
    // Ouvrir, masquer et modifier montrent déjà leur bouton, juste à côté
    ...(current !== ADD && !isHidden(current) ? [['confirm', t('arrange.hold'), 'hold']] : []),
    ['cancel', t('nav.games')],
    ['menu', t('header.settings')]
  ];
}

/** Croix / A : ouvrir, remettre une application masquée, ou ajouter un site */
export function launchMediaApp() {
  const app = chosenApp();
  if (state.mediaApps.editing || !app) return;
  if (app === ADD) return startEditing();
  if (isHidden(app)) return setHidden(app, false);
  if (!hasTauri) {
    showToast(t('media.preview_open', { name: app.name }));
    return;
  }
  if (app.needs_chrome) return invokeBackend('open_download_page', { program: 'chrome' }).catch((err) => showToast(String(err), true));
  return launchApp({ id: app.id, title: app.name, image: backdropOf(app)!, poster: posterOf(app)! }, () =>
    invokeBackend('launch_media_app', { appId: app.id })
  );
}

function stopEditing() {
  state.mediaApps.editing = false;
  if (window.VesperKeyboard.isOpen()) closeKeyboard();
  showApp(state.mediaApps.index);
}

/* Masquer, afficher, ajouter, modifier, retirer */

const showAppById = (id: string) => showApp(Math.max(0, railItems().findIndex((app) => app.id === id)));

function setHidden(app: MediaAppItem, hidden: boolean) {
  const { layout } = state;
  layout.hidden_media = layout.hidden_media.filter((id) => id !== app.id).concat(hidden ? app.id : []);
  saveLayout();
  if (!hidden) return showAppById(app.id);
  showApp(state.mediaApps.index);
  showToast(t('media.hidden_toast', { name: app.name }), false, {
    actionLabel: t('common.cancel'),
    onAction: () => setHidden(app, false)
  });
}

/** Carré / X : masquer une application, ou retirer un site ajouté */
export function mediaWest() {
  const app = chosenApp();
  if (state.mediaApps.editing || app === ADD || isHidden(app)) return;
  if (!app.custom) return setHidden(app, true);
  openConfirmModal({
    title: t('media.remove_title', { name: app.name }),
    message: t('media.remove_message'),
    confirmLabel: t('library.folders.remove_btn'),
    onConfirm: async () => {
      try {
        state.mediaApps.list = (await invokeBackend('remove_media_site', { id: app.id })) || [];
        showApp(state.mediaApps.index);
      } catch (err) {
        showToast(String(err), true);
      }
    }
  });
}

/** Triangle / Y : l'adresse d'un serveur ou d'un site, ou les applications masquées */
export function mediaNorth() {
  const { mediaApps: media } = state;
  const app = chosenApp();
  if (media.editing || media.showHidden && app === ADD) return;
  if (app === ADD) {
    const hidden = allApps().find(isHidden);
    if (!hidden) return;
    media.showHidden = true;
    showAppById(hidden.id);
  } else if ((app.custom || app.configurable_url) && !isHidden(app)) startEditing();
}

/** Nom proposé pour un site : « www.arte.tv » donne « Arte » */
export function siteName(address: string) {
  let host;
  try {
    host = new URL(address.includes('://') ? address : `https://${address}`).hostname.replace(/^www\./, '');
  } catch (_) {
    return ''; // pas encore une adresse
  }
  if (/^[\d.]+$/.test(host)) return host;
  const name = host.replace(/(\.(co|com|org|net|gov|ac))?\.[^.]+$/, '').split('.').at(-1);
  return name!.charAt(0).toUpperCase() + name!.slice(1);
}

function typeIn(input: HTMLInputElement, onConfirm: () => unknown) {
  if (state.usingPad) openKeyboardFor(input, { onConfirm, onClose: stopEditing });
  else {
    input.focus();
    input.select();
  }
}

/** Adresse du serveur Plex ou Jellyfin, ou adresse et nom d'un site */
function startEditing() {
  state.mediaApps.editing = true;
  draft = null;
  asked = false;
  onDiscord = null;
  showApp(state.mediaApps.index);
  const url = (document.getElementById('mediaUrl') as HTMLInputElement | null);
  const name = (document.getElementById('mediaName') as HTMLInputElement | null);
  for (const input of [url, name].filter(Boolean)) {
    input!.addEventListener('keydown', (e) => {
      if (e.key !== 'Enter' && e.key !== 'Escape') return;
      e.preventDefault();
      e.stopPropagation();
      if (e.key === 'Enter') save();
      else stopEditing();
    });
  }
  if (name) {
    // Le nom suit l'adresse tant qu'on ne l'a pas choisi soi-même
    let mine = Boolean(name.value);
    name.addEventListener('input', () => (mine = Boolean(name.value.trim())));
    url!.addEventListener('input', () => mine || (name.value = siteName(url!.value.trim())));
    renderPicture();
  }
  askAddress();
}

function askAddress() {
  const name = (document.getElementById('mediaName') as HTMLInputElement | null);
  typeIn(((document.getElementById('mediaUrl') as HTMLInputElement)), name ? () => typeIn(name, askPicture) : save);
}

/** Un champ touché du doigt : la suite est la même que s'il s'était ouvert seul */
export function typeMediaField(input: HTMLInputElement) {
  if (input.id === 'mediaName') typeIn(input, askPicture);
  else askAddress();
}

async function save() {
  const app = chosenApp();
  const url = (document.getElementById('mediaUrl') as HTMLInputElement).value.trim();
  const name = (document.getElementById('mediaName') as HTMLInputElement | null);
  const known = allApps().map((other) => other.id);
  let id = app.id;
  try {
    if (name) {
      const site = { id: app.custom ? app.id : '', name: name.value.trim() || siteName(url), url, image: (draft === null && app.image) || '', on_discord: isOnDiscord(app) };
      state.mediaApps.list = (await invokeBackend('save_media_site', { site, picture: draft || null })) || [];
      const added = allApps().find((other) => !known.includes(other.id));
      if (added) id = added.id;
      showToast(t('media.site_saved', { name: site.name }), false, { kind: 'success' });
    } else {
      if (hasTauri) state.mediaApps.list = (await invokeBackend('save_media_app_url', { appId: app.id, url })) || [];
      else app.url = url || app.default_url;
      showToast(t('media.url_saved', { name: app.name }), false, { kind: 'success' });
    }
    stopEditing();
    showAppById(id);
  } catch (err) {
    showToast(String(err), true);
    if (state.mediaApps.editing) askAddress(); // rien de ce qui est tapé n'est perdu
  }
}
