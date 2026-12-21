/* Clips et captures */
import { invokeBackend } from './backend.js';
import { openConfirmModal } from './confirm.js';
import { padLabels } from './controller-help.js';
import { refreshGlyphs, showToast } from './feedback.js';
import { escapeHtml, formatBytes, formatClipLength, formatMoment } from './format.js';
import { openSettings, refreshSettings, renderSettings } from './settings.js';
import { state } from './state.js';

/* Clips et captures (clips/) */

export function clipLength() {
  const seconds = state.globalProfile.clips_seconds || 60;
  return seconds < 60 ? `${seconds} dernières secondes` : seconds === 60 ? '60 dernières secondes' : `${seconds / 60} dernières minutes`;
}

export function getClipItems() {
  const { clips_enabled: enabled } = state.globalProfile;
  return [
    enabled
      ? { label: 'Enregistrer le clip', sub: `Les ${clipLength()}`, keepOpen: true, run: saveClip }
      : {
          label: 'Activer les clips',
          sub: 'Pour garder les meilleurs moments',
          run: () => openSettings('global', 'clips')
        },
    { label: 'Prendre une capture', sub: 'Revient au jeu, puis prend l’image', toGame: true, run: takeScreenshot },
    { label: 'Voir mes clips', sub: 'Vidéos et captures', run: openClips }
  ];
}

async function saveClip() {
  showToast('Enregistrement du clip…');
  try {
    clipSaved(await invokeBackend('clip_save'));
  } catch (err) {
    showToast(String(err), true);
  }
}

async function takeScreenshot() {
  try {
    clipSaved(await invokeBackend('clip_screenshot'));
  } catch (err) {
    showToast(String(err), true);
  }
}

export function clipSaved(clip) {
  if (!clip) return;
  if (state.clips) state.clips = [clip, ...state.clips.filter((c) => c.id !== clip.id)];
  if (state.settings.mode === 'clips') renderSettings();
  showToast(
    clip.kind === 'video' ? `Clip enregistré : ${formatClipLength(clip.duration_ms / 1000)}.` : 'Capture enregistrée.',
    false,
    {
      kind: 'clip',
      title: clip.kind === 'video' ? 'Clip enregistré' : 'Capture enregistrée',
      body: clip.kind === 'video' ? `${clip.game} · ${formatClipLength(clip.duration_ms / 1000)}` : clip.game,
      thumb: clip.thumb || null
    }
  );
}

export async function openClips() {
  openSettings('clips');
  try {
    state.clips = (await invokeBackend('clips_list')) || [];
  } catch (err) {
    state.clips = [];
    showToast(String(err), true);
  }
  if (state.settings.mode === 'clips') refreshSettings();
}

export function getClipSettings() {
  const { clips } = state;
  const part = (label, list) => ({
    label: `${label} (${list.length})`,
    rows: list.map((clip) => ({
      label: clip.game,
      hint: formatMoment(clip.created),
      wide: clip.thumb || '',
      text: clip.kind === 'video' ? formatClipLength(clip.duration_ms / 1000) : formatBytes(clip.size),
      run: () => openViewer(clip.id)
    }))
  });
  if (!clips) return [{ label: 'Clips', note: 'Recherche des clips…', rows: [] }];
  const parts = [
    part('Vidéos', clips.filter((c) => c.kind === 'video')),
    part('Captures', clips.filter((c) => c.kind === 'image'))
  ].filter((p) => p.rows.length);
  if (parts.length) return parts;
  return [
    {
      label: 'Clips',
      note: state.globalProfile.clips_enabled
        ? state.usingPad
          ? `Aucun clip pour le moment. En jeu, gardez le bouton ${padLabels().create} appuyé une seconde, ou passez par le ${padLabels().guide}.`
          : 'Aucun clip pour le moment. En jeu, passez par le Centre de contrôle.'
        : 'Aucun clip pour le moment. L’enregistrement est désactivé.',
      rows: [{ label: 'Réglages des clips', run: () => openSettings('global', 'clips') }]
    }
  ];
}

export function openViewer(id) {
  state.viewer = { id };
  renderViewer();
}

export function openMediaViewer({ kind, src, title, gallery = [], index = 0 }) {
  if (!src) return;
  state.viewer = { external: true, kind, src, title: title || '', gallery, index };
  renderViewer();
}

export function closeViewer() {
  if (!state.viewer) return;
  state.viewer = null;
  const el = document.getElementById('clipViewer');
  el.classList.remove('open');
  el.innerHTML = ''; // arrête la vidéo
}

// Les clips de la même sorte, dans l'ordre de la liste
function viewerClips() {
  if (state.viewer && state.viewer.external) {
    return { clip: null, list: [] };
  }
  const clip = state.clips.find((c) => c.id === state.viewer.id);
  return { clip, list: clip ? state.clips.filter((c) => c.kind === clip.kind) : [] };
}

function renderExternalViewer() {
  const v = state.viewer;
  const el = document.getElementById('clipViewer');
  const isVideo = v.kind === 'video';
  const gallery = Array.isArray(v.gallery) ? v.gallery : [];
  const at = v.index || 0;
  el.innerHTML = `
    ${
      isVideo
        ? `<video src="${escapeHtml(v.src)}" autoplay controls playsinline></video>`
        : `<img src="${escapeHtml(v.src)}" alt="${escapeHtml(v.title)}" />`
    }
    <div class="clip-bar">
      <div class="clip-title"><strong>${escapeHtml(v.title)}</strong><span>${
        isVideo ? 'Bande-annonce' : gallery.length > 1 ? `Capture ${at + 1} / ${gallery.length}` : 'Capture officielle'
      }</span></div>
      ${isVideo ? '<div class="clip-progress"><span class="set-bar"><span></span></span><span class="clip-time"></span></div>' : ''}
      <div class="clip-actions">
        ${[
          ...(isVideo ? [['confirm', 'Lecture, pause']] : []),
          ...(gallery.length > 1 ? [['lb', 'Précédent', at <= 0], ['rb', 'Suivant', at >= gallery.length - 1]] : []),
          ['cancel', 'Retour']
        ]
          .map(
            ([action, label, off]) =>
              `<button type="button" class="btn-secondary btn-compact" data-clip-action="${action}" ${off ? 'disabled' : ''}><span class="pad-glyph" data-pad-btn="${action}"></span>${label}</button>`
          )
          .join('')}
      </div>
    </div>`;
  el.querySelectorAll('[data-clip-action]').forEach((btn) => {
    btn.onclick = () => viewerAction(btn.getAttribute('data-clip-action'));
  });
  el.onmousemove = showClipBar;
  el.classList.add('open');
  const video = el.querySelector('video');
  if (video) {
    const total = () => (Number.isFinite(video.duration) ? video.duration : 0);
    const show = () => {
      const span = el.querySelector('.set-bar span');
      const time = el.querySelector('.clip-time');
      if (span) span.style.width = `${total() ? (video.currentTime * 100) / total() : 0}%`;
      if (time) time.textContent = `${formatClipLength(video.currentTime)} / ${formatClipLength(total())}`;
    };
    video.ontimeupdate = show;
    video.onloadedmetadata = show;
    video.onerror = () => showToast('Impossible de lire la bande-annonce.', true);
    const bar = () => el.classList.toggle('playing', !video.paused);
    video.onplay = bar;
    video.onpause = bar;
    video.onclick = () => viewerAction('confirm');
    const prog = el.querySelector('.clip-progress .set-bar');
    if (prog) {
      prog.onclick = (e) => {
        const { left, width } = e.currentTarget.getBoundingClientRect();
        if (width && total()) video.currentTime = Math.max(0, Math.min(1, (e.clientX - left) / width)) * total();
      };
    }
    show();
  }
  refreshGlyphs();
}

function renderViewer() {
  if (state.viewer && state.viewer.external) {
    renderExternalViewer();
    return;
  }
  const { clip, list } = viewerClips();
  if (!clip) {
    closeViewer();
    return;
  }
  const at = list.indexOf(clip);
  const isVideo = clip.kind === 'video';
  const el = document.getElementById('clipViewer');
  el.innerHTML = `
    ${
      isVideo
        ? `<video src="${escapeHtml(clip.path)}" poster="${escapeHtml(clip.thumb || '')}" autoplay></video>`
        : `<img src="${escapeHtml(clip.path)}" alt="Capture de ${escapeHtml(clip.game)}" />`
    }
    <div class="clip-bar">
      <div class="clip-title"><strong>${escapeHtml(clip.game)}</strong><span>${formatMoment(clip.created)}</span></div>
      ${isVideo ? '<div class="clip-progress"><span class="set-bar"><span></span></span><span class="clip-time"></span></div>' : ''}
      <div class="clip-actions">
        ${[
          ...(isVideo ? [['confirm', 'Lecture, pause']] : []),
          ['lb', 'Précédent', at <= 0],
          ['rb', 'Suivant', at >= list.length - 1],
          ['north', 'Ouvrir le dossier'],
          ['west', 'Supprimer'],
          ['cancel', 'Retour']
        ]
          .map(
            ([action, label, off]) =>
              `<button type="button" class="btn-secondary btn-compact" data-clip-action="${action}" ${off ? 'disabled' : ''}><span class="pad-glyph" data-pad-btn="${action}"></span>${label}</button>`
          )
          .join('')}
      </div>
    </div>`;
  el.querySelectorAll('[data-clip-action]').forEach((btn) => {
    btn.onclick = () => viewerAction(btn.getAttribute('data-clip-action'));
  });
  el.onmousemove = showClipBar;
  el.classList.add('open');
  const video = el.querySelector('video');
  if (video) {
    const total = () => (Number.isFinite(video.duration) ? video.duration : clip.duration_ms / 1000) || 0;
    const show = () => {
      el.querySelector('.set-bar span').style.width = `${total() ? (video.currentTime * 100) / total() : 0}%`;
      el.querySelector('.clip-time').textContent = `${formatClipLength(video.currentTime)} / ${formatClipLength(total())}`;
    };
    video.ontimeupdate = show;
    video.onloadedmetadata = show;
    video.onerror = () => showToast('Cette vidéo ne peut pas être lue ici. Elle reste dans le dossier Vidéos, Vesper.', true);
    const bar = () => el.classList.toggle('playing', !video.paused);
    video.onplay = bar;
    video.onpause = bar;
    video.onclick = () => viewerAction('confirm');
    el.querySelector('.clip-progress .set-bar').onclick = (e) => {
      const { left, width } = e.currentTarget.getBoundingClientRect();
      if (width && total()) video.currentTime = Math.max(0, Math.min(1, (e.clientX - left) / width)) * total();
    };
    show();
  }
  refreshGlyphs();
}

// La souris bouge : la barre revient sur la vidéo, puis s'efface
let barTimer = null;

function showClipBar() {
  const el = document.getElementById('clipViewer');
  el.classList.add('awake');
  clearTimeout(barTimer);
  barTimer = setTimeout(() => el.classList.remove('awake'), 2500);
  if (typeof barTimer.unref === 'function') barTimer.unref();
}

export function viewerAction(action) {
  if (state.viewer && state.viewer.external) {
    const v = state.viewer;
    const video = document.querySelector('#clipViewer video');
    if (action === 'cancel') closeViewer();
    else if (action === 'confirm' && video) {
      if (video.paused) video.play().catch(() => {});
      else video.pause();
    } else if ((action === 'left' || action === 'right') && video) {
      video.currentTime = Math.max(0, video.currentTime + (action === 'right' ? 5 : -5));
    } else if (['lb', 'rb', 'lt', 'rt', 'left', 'right'].includes(action) && v.gallery && v.gallery.length > 1) {
      const nextIdx = (v.index || 0) + (['rb', 'rt', 'right'].includes(action) ? 1 : -1);
      if (nextIdx >= 0 && nextIdx < v.gallery.length) {
        openMediaViewer({ ...v, src: v.gallery[nextIdx], index: nextIdx });
      }
    }
    return;
  }
  const { clip, list } = viewerClips();
  const video = document.querySelector('#clipViewer video');
  if (action === 'cancel') closeViewer();
  else if (action === 'confirm' && video) {
    if (video.paused) video.play().catch(() => {});
    else video.pause();
  } else if ((action === 'left' || action === 'right') && video) {
    video.currentTime = Math.max(0, video.currentTime + (action === 'right' ? 5 : -5));
  } else if (['lb', 'rb', 'lt', 'rt', 'left', 'right'].includes(action)) {
    const next = list[list.indexOf(clip) + (['rb', 'rt', 'right'].includes(action) ? 1 : -1)];
    if (next) openViewer(next.id);
  } else if (action === 'north') {
    invokeBackend('clip_reveal', { id: clip.id }).catch((err) => showToast(String(err), true));
  } else if (action === 'west') {
    if (video) video.pause();
    openConfirmModal({
      title: clip.kind === 'video' ? 'Supprimer ce clip ?' : 'Supprimer cette capture ?',
      message: 'Le fichier va dans la corbeille de Windows.',
      confirmLabel: 'Supprimer',
      onConfirm: () => deleteClip(clip)
    });
  }
}

async function deleteClip(clip) {
  closeViewer(); // Windows refuse de supprimer une vidéo en cours de lecture
  try {
    await invokeBackend('clip_delete', { id: clip.id });
    state.clips = state.clips.filter((c) => c.id !== clip.id);
  } catch (err) {
    showToast(String(err), true);
  }
  if (state.settings.mode === 'clips') refreshSettings();
}

// Dit si la carte graphique sait enregistrer
export async function refreshClipStatus() {
  try {
    state.clipStatus = await invokeBackend('clips_status');
  } catch (_) {
    return;
  }
  if (state.settings.mode === 'global') refreshSettings();
}
