/* Clips et captures */
import { invokeBackend } from './backend.js';
import { captureWords } from './clip-gesture.js';
import { openConfirmModal } from './confirm.js';
import { padFamily, padLabels } from './controller-help.js';
import { refreshGlyphs, showToast } from './feedback.js';
import { escapeHtml, formatBytes, formatClipLength, formatMoment } from './format.js';
import { t } from './i18n.js';
import { isPro, requirePro } from './pro.js';
import { openSettings, refreshSettings, renderSettings } from './settings.js';
import { state } from './state.js';
import type { QuickItem, SettingsCategory, ViewerState } from './types.js';
import type { Clip } from './backend-types.js';

/* Clips et captures (clips/) */

export function clipLength() {
  const seconds = state.globalProfile.clips_seconds || 60;
  return seconds < 60
    ? t('clips.last_seconds', { count: seconds })
    : seconds === 60
      ? t('clips.last_60_seconds')
      : t('clips.last_minutes', { count: seconds / 60 });
}

export function getClipItems(): QuickItem[] {
  const { clips_enabled: enabled } = state.globalProfile;
  // Le geste est rappelé là où on cherche les clips : la fois suivante, plus besoin du menu
  const { clip, image, keys, imageKeys } = captureWords(state.globalProfile, padFamily());
  const shortcut = state.usingPad ? clip : keys;
  const imageShortcut = state.usingPad ? image : imageKeys;
  return [
    enabled
      ? { label: t('clips.save'), sub: `${t('clips.save_sub', { length: clipLength() })} · ${shortcut}`, keepOpen: true, run: saveClip }
      : {
          label: t('clips.enable'),
          sub: `${t('clips.enable_sub')} · ${shortcut}`,
          run: () => openSettings('global', 'clips')
        },
    {
      label: t('clips.take_screenshot'),
      sub: imageShortcut ? t('clips.shortcut_image_pad', { image: imageShortcut }) : t('clips.take_screenshot_sub'),
      toGame: true,
      run: takeScreenshot
    },
    { label: t('clips.view_all'), sub: t('quick.clips_sub'), run: openClips }
  ];
}

async function saveClip() {
  showToast(t('clips.saving'), false, { kind: 'clip' });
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

export function clipSaved(clip: Clip | null) {
  if (!clip) return;
  if (state.clips) state.clips = [clip, ...state.clips.filter((c) => c.id !== clip.id)];
  if (state.settings.mode === 'clips') renderSettings();
  showToast(
    clip.kind === 'video' ? t('clips.saved_video_toast', { duration: formatClipLength(clip.duration_ms! / 1000) }) : t('clips.saved_image_toast'),
    false,
    {
      kind: 'clip',
      title: clip.kind === 'video' ? t('clips.saved_video_title') : t('clips.saved_image_title'),
      body: clip.kind === 'video' ? `${clip.game} · ${formatClipLength(clip.duration_ms! / 1000)}` : clip.game,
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

export function getClipSettings(): SettingsCategory[] {
  const { clips } = state;
  const part = (label: string, list: Clip[]) => ({
    label: `${label} (${list.length})`,
    rows: list.map((clip) => ({
      label: clip.game,
      hint: formatMoment(clip.created),
      wide: clip.thumb || '',
      text: clip.kind === 'video' ? formatClipLength(clip.duration_ms! / 1000) : formatBytes(clip.size),
      run: () => openViewer(clip.id)
    }))
  });
  if (!clips) return [{ label: t('quick.clips'), note: t('clips.searching'), rows: [] }];
  const parts = [
    part(t('clips.videos'), clips.filter((c) => c.kind === 'video')),
    part(t('clips.screenshots'), clips.filter((c) => c.kind === 'image'))
  ].filter((p) => p.rows.length);
  if (parts.length) return parts;
  return [
    {
      label: t('quick.clips'),
      note: state.globalProfile.clips_enabled
        ? state.usingPad
          ? t('clips.empty_pad', { ...captureWords(state.globalProfile, padFamily()), guide: padLabels().guide })
          : t('clips.empty_kb', captureWords(state.globalProfile, padFamily()))
        : t('clips.empty_disabled'),
      rows: [{ label: t('clips.settings'), run: () => openSettings('global', 'clips') }]
    }
  ];
}

export function openViewer(id: string) {
  state.viewer = { id };
  renderViewer();
}

export function openMediaViewer({ kind, src, title, caption = '', gallery = [], index = 0 }: ViewerState) {
  if (!src) return;
  state.viewer = { external: true, kind, src, title: title || '', caption, gallery, index };
  renderViewer();
}

export function closeViewer() {
  if (!state.viewer) return;
  state.viewer = null;
  const el = document.getElementById('clipViewer');
  el!.classList.remove('open', 'trimming');
  el!.innerHTML = ''; // arrête la vidéo
}

// Les clips de la même sorte, dans l'ordre de la liste
function viewerClips() {
  if (state.viewer && state.viewer.external) {
    return { clip: null, list: [] as Clip[] };
  }
  const clip = state.clips!.find((c) => c.id === state.viewer!.id);
  return { clip, list: clip ? state.clips!.filter((c) => c.kind === clip.kind) : [] };
}

function renderExternalViewer() {
  const v = state.viewer;
  const el = document.getElementById('clipViewer');
  const isVideo = v!.kind === 'video';
  const gallery = Array.isArray(v!.gallery) ? v!.gallery : [];
  const at = v!.index || 0;
  el!.innerHTML = `
    ${
      isVideo
        ? `<video src="${escapeHtml(v!.src)}" autoplay controls playsinline></video>`
        : `<img src="${escapeHtml(v!.src)}" alt="${escapeHtml(v!.title)}" />`
    }
    <div class="clip-bar">
      <div class="clip-title"><strong>${escapeHtml(v!.title)}</strong><span>${escapeHtml(
        v!.caption ? v!.caption : isVideo ? t('clips.trailer') : gallery.length > 1 ? t('clips.capture_counter', { current: at + 1, total: gallery.length }) : t('clips.official_capture')
      )}</span></div>
      ${isVideo ? '<div class="clip-progress"><span class="set-bar"><span></span></span><span class="clip-time"></span></div>' : ''}
      <div class="clip-actions">
        ${[
          ...(isVideo ? [['confirm', t('clips.play_pause')]] : []),
          ...(gallery.length > 1 ? [['lb', t('music.previous'), at <= 0], ['rb', t('music.next'), at >= gallery.length - 1]] : []),
          ['cancel', t('settings.back')]
        ]
          .map(
            ([action, label, off]) =>
              `<button type="button" class="btn-secondary btn-compact" data-clip-action="${action}" ${off ? 'disabled' : ''}><span class="pad-glyph" data-pad-btn="${action}"></span>${escapeHtml(label)}</button>`
          )
          .join('')}
      </div>
    </div>`;
  el!.querySelectorAll<HTMLElement>('[data-clip-action]').forEach((btn) => {
    btn.onclick = () => viewerAction(btn.getAttribute('data-clip-action'));
  });
  el!.onmousemove = showClipBar;
  el!.classList.add('open');
  const video = el!.querySelector<HTMLVideoElement>('video');
  if (video) {
    const total = () => (Number.isFinite(video.duration) ? video.duration : 0);
    const show = () => {
      const span = el!.querySelector<HTMLElement>('.set-bar span');
      const time = el!.querySelector<HTMLElement>('.clip-time');
      if (span) span.style.width = `${total() ? (video.currentTime * 100) / total() : 0}%`;
      if (time) time.textContent = `${formatClipLength(video.currentTime)} / ${formatClipLength(total())}`;
    };
    video.ontimeupdate = show;
    video.onloadedmetadata = show;
    video.onerror = () => showToast(t('clips.trailer_error'), true);
    const bar = () => el!.classList.toggle('playing', !video.paused);
    video.onplay = bar;
    video.onpause = bar;
    video.onclick = () => viewerAction('confirm');
    const prog = el!.querySelector<HTMLElement>('.clip-progress .set-bar');
    if (prog) {
      prog.onclick = (e) => {
        const { left, width } = (e.currentTarget as HTMLElement).getBoundingClientRect();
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
  if (state.viewer!.trim) {
    renderTrim(clip);
    return;
  }
  const at = list.indexOf(clip);
  const isVideo = clip.kind === 'video';
  const el = document.getElementById('clipViewer');
  el!.innerHTML = `
    ${
      isVideo
        ? `<video src="${escapeHtml(clip.path)}" poster="${escapeHtml(clip.thumb || '')}" autoplay></video>`
        : `<img src="${escapeHtml(clip.path)}" alt="${escapeHtml(t('clips.capture_alt', { game: clip.game }))}" />`
    }
    <div class="clip-bar">
      <div class="clip-title"><strong>${escapeHtml(clip.game)}</strong><span>${formatMoment(clip.created)}</span></div>
      ${isVideo ? '<div class="clip-progress"><span class="set-bar"><span></span></span><span class="clip-time"></span></div>' : ''}
      <div class="clip-actions">
        ${[
          ...(isVideo ? [['confirm', t('clips.play_pause')]] : []),
          ['lb', t('music.previous'), at <= 0],
          ['rb', t('music.next'), at >= list.length - 1],
          ...(isVideo ? [['menu', t('clips.trim'), (clip.duration_ms || 0) < 2000]] : []),
          ['north', t('common.open_folder')],
          ['west', t('common.delete')],
          ['cancel', t('settings.back')]
        ]
          .map(
            ([action, label, off]) =>
              `<button type="button" class="btn-secondary btn-compact" data-clip-action="${action}" ${off ? 'disabled' : ''}><span class="pad-glyph" data-pad-btn="${action}"></span>${escapeHtml(label)}</button>`
          )
          .join('')}
      </div>
    </div>`;
  el!.querySelectorAll<HTMLElement>('[data-clip-action]').forEach((btn) => {
    btn.onclick = () => viewerAction(btn.getAttribute('data-clip-action'));
  });
  el!.onmousemove = showClipBar;
  el!.classList.add('open');
  const video = el!.querySelector<HTMLVideoElement>('video');
  if (video) {
    const total = () => (Number.isFinite(video.duration) ? video.duration : clip.duration_ms! / 1000) || 0;
    const show = () => {
      el!.querySelector<HTMLElement>('.set-bar span')!.style.width = `${total() ? (video.currentTime * 100) / total() : 0}%`;
      el!.querySelector<HTMLElement>('.clip-time')!.textContent = `${formatClipLength(video.currentTime)} / ${formatClipLength(total())}`;
    };
    video.ontimeupdate = () => {
      show();
      // La partie gardée se regarde seule
      const trim = state.viewer?.trim;
      if (trim && !video.paused && video.currentTime >= trim.end) video.pause();
    };
    video.onloadedmetadata = show;
    video.onerror = () => showToast(t('clips.video_error'), true);
    const bar = () => el!.classList.toggle('playing', !video.paused);
    video.onplay = bar;
    video.onpause = bar;
    video.onclick = () => !state.viewer?.trim && viewerAction('confirm');
    el!.querySelector<HTMLElement>('.clip-progress .set-bar')!.onclick = (e) => {
      const { left, width } = (e.currentTarget as HTMLElement).getBoundingClientRect();
      if (width && total()) video.currentTime = Math.max(0, Math.min(1, (e.clientX - left) / width)) * total();
    };
    show();
  }
  refreshGlyphs();
}

/* Raccourcir un clip : la vidéo reste la même, seules les actions et la barre changent */

const viewerVideo = () => document.querySelector<HTMLVideoElement>('#clipViewer video');

function startTrim(clip: Clip) {
  if (!isPro()) {
    closeViewer();
    requirePro();
    return;
  }
  const video = viewerVideo();
  const total = video && Number.isFinite(video.duration) ? video.duration : (clip.duration_ms || 0) / 1000;
  if (total < 2) return;
  if (video) video.pause();
  state.viewer!.trim = { start: 0, end: total };
  renderTrim(clip);
}

function renderTrim(clip: Clip) {
  const el = document.getElementById('clipViewer')!;
  const { start, end, busy } = state.viewer!.trim!;
  const video = viewerVideo();
  const total = video && Number.isFinite(video.duration) ? video.duration : (clip.duration_ms || 0) / 1000;
  const place = (seconds: number) => `${total ? (seconds * 100) / total : 0}%`;
  el.classList.add('trimming');
  el.querySelector('.clip-title span')!.textContent = busy
    ? t('clips.trim_saving')
    : t('clips.trim_kept', { start: formatClipLength(start), end: formatClipLength(end) });
  const bar = el.querySelector<HTMLElement>('.clip-progress .set-bar')!;
  let kept = bar.querySelector<HTMLElement>('i');
  if (!kept) {
    kept = document.createElement('i');
    bar.append(kept);
  }
  kept.style.left = place(start);
  kept.style.width = place(end - start);
  el.querySelector('.clip-actions')!.innerHTML = [
    ['lb', t('clips.trim_start')],
    ['rb', t('clips.trim_end')],
    ['north', t('clips.trim_play')],
    ['confirm', t('clips.trim_save')],
    ['cancel', t('settings.back')]
  ]
    .map(
      ([action, label]) =>
        `<button type="button" class="btn-secondary btn-compact" data-clip-action="${action}" ${busy ? 'disabled' : ''}><span class="pad-glyph" data-pad-btn="${action}"></span>${escapeHtml(label)}</button>`
    )
    .join('');
  el.querySelectorAll<HTMLElement>('[data-clip-action]').forEach((btn) => {
    btn.onclick = () => viewerAction(btn.getAttribute('data-clip-action'));
  });
  refreshGlyphs();
}

function leaveTrim() {
  if (!state.viewer) return;
  delete state.viewer.trim;
  document.getElementById('clipViewer')!.classList.remove('trimming');
  renderViewer();
}

function trimAction(action: string | null, clip: Clip) {
  const trim = state.viewer!.trim!;
  const video = viewerVideo();
  if (trim.busy) return;
  if (action === 'cancel') leaveTrim();
  else if (action === 'confirm') saveTrim(clip);
  else if (!video) return;
  else if (['left', 'right', 'lt', 'rt'].includes(action!)) {
    const step = { left: -1, right: 1, lt: -5, rt: 5 }[action as 'left'];
    video.pause();
    video.currentTime = Math.max(0, Math.min(Number.isFinite(video.duration) ? video.duration : trim.end, video.currentTime + step));
  } else if (action === 'lb' || action === 'rb') {
    const next = action === 'lb' ? { ...trim, start: video.currentTime } : { ...trim, end: video.currentTime };
    if (next.end - next.start < 1) {
      showToast(t('clips.trim_short'), true);
      return;
    }
    state.viewer!.trim = next;
    renderTrim(clip);
  } else if (action === 'north') {
    video.currentTime = trim.start;
    video.play().catch(() => {});
  }
}

async function saveTrim(clip: Clip) {
  const viewer = state.viewer!;
  const { start, end } = viewer.trim!;
  viewer.trim!.busy = true;
  renderTrim(clip);
  try {
    const part = await invokeBackend('clip_trim', { id: clip.id, startMs: Math.round(start * 1000), endMs: Math.round(end * 1000) });
    if (!part) {
      leaveTrim();
      return;
    }
    state.clips = [part, ...(state.clips || []).filter((c) => c.id !== part.id)];
    if (state.settings.mode === 'clips') renderSettings();
    showToast(t('clips.trim_done', { duration: formatClipLength(part.duration_ms! / 1000) }), false, { kind: 'clip' });
    // Parti ailleurs pendant ce temps : on n'y ramène pas
    if (state.viewer === viewer) {
      document.getElementById('clipViewer')!.classList.remove('trimming');
      openViewer(part.id);
    }
  } catch (err) {
    showToast(String(err), true);
    if (state.viewer === viewer) {
      viewer.trim!.busy = false;
      renderTrim(clip);
    }
  }
}

// La souris bouge : la barre revient sur la vidéo, puis s'efface
let barTimer: ReturnType<typeof setTimeout> | null = null;

function showClipBar() {
  const el = document.getElementById('clipViewer');
  el!.classList.add('awake');
  clearTimeout(barTimer!);
  barTimer = setTimeout(() => el!.classList.remove('awake'), 2500);
  if (typeof barTimer.unref === 'function') barTimer.unref();
}

export function viewerAction(action: string | null) {
  if (state.viewer && state.viewer.external) {
    const v = state.viewer;
    const video = document.querySelector<HTMLVideoElement>('#clipViewer video');
    if (action === 'cancel') closeViewer();
    else if (action === 'confirm' && video) {
      if (video.paused) video.play().catch(() => {});
      else video.pause();
    } else if ((action === 'left' || action === 'right') && video) {
      video.currentTime = Math.max(0, video.currentTime + (action === 'right' ? 5 : -5));
    } else if (['lb', 'rb', 'lt', 'rt', 'left', 'right'].includes(action!) && v.gallery && v.gallery.length > 1) {
      const nextIdx = (v.index || 0) + (['rb', 'rt', 'right'].includes(action!) ? 1 : -1);
      if (nextIdx >= 0 && nextIdx < v.gallery.length) {
        openMediaViewer({ ...v, src: v.gallery[nextIdx], index: nextIdx });
      }
    }
    return;
  }
  const { clip, list } = viewerClips();
  const video = document.querySelector<HTMLVideoElement>('#clipViewer video');
  if (state.viewer?.trim && clip) trimAction(action, clip);
  else if (action === 'menu' && clip?.kind === 'video') startTrim(clip);
  else if (action === 'cancel') closeViewer();
  else if (action === 'confirm' && video) {
    if (video.paused) video.play().catch(() => {});
    else video.pause();
  } else if ((action === 'left' || action === 'right') && video) {
    video.currentTime = Math.max(0, video.currentTime + (action === 'right' ? 5 : -5));
  } else if (['lb', 'rb', 'lt', 'rt', 'left', 'right'].includes(action!)) {
    const next = list[list.indexOf(clip!) + (['rb', 'rt', 'right'].includes(action!) ? 1 : -1)];
    if (next) openViewer(next.id);
  } else if (action === 'north') {
    invokeBackend('clip_reveal', { id: clip!.id }).catch((err) => showToast(String(err), true));
  } else if (action === 'west') {
    if (video) video.pause();
    openConfirmModal({
      title: clip!.kind === 'video' ? t('clips.delete_video_title') : t('clips.delete_image_title'),
      message: t('clips.delete_msg'),
      confirmLabel: t('common.delete'),
      onConfirm: () => deleteClip(clip!)
    });
  }
}

async function deleteClip(clip: Clip) {
  closeViewer(); // Windows refuse de supprimer une vidéo en cours de lecture
  try {
    await invokeBackend('clip_delete', { id: clip.id });
    state.clips = state.clips!.filter((c) => c.id !== clip.id);
  } catch (err) {
    showToast(String(err), true);
  }
  if (state.settings.mode === 'clips') refreshSettings();
}

// Dit si la carte graphique sait enregistrer
export async function refreshClipStatus() {
  try {
    [state.clipStatus, state.clipsPlace] = await Promise.all([invokeBackend('clips_status'), invokeBackend('clips_place')]);
  } catch (_) {
    return;
  }
  if (state.settings.mode === 'global') refreshSettings();
}
