/* Écran Musique : Spotify, lecteur et paroles */
import { keepInPage } from './page-store.js';
import { invokeBackend } from './backend.js';
import { sayDone, showToast } from './feedback.js';
import { escapeHtml, formatTrackTime } from './format.js';
import { renderHeader } from './header.js';
import { t, tCount } from './i18n.js';
import { prefersReducedMotion } from './prefs.js';
import { pointerHelpText, renderQuickMenu } from './quick-menu.js';
import { openSettings, openSettingsPage, refreshSettings, renderSettings, settingsHeadHtml } from './settings.js';
import { VOLUME_STEP } from './sound.js';
import { hasTauri, state } from './state.js';
import type { Commands, MusicApp, MusicState, NowPlaying, Playlist } from './backend-types.js';
import type { QuickItem, SettingsCategory, SettingsRow } from './types.js';

const SPOTIFY = 'spotify';

/** Celle que Vesper ouvre. Sans choix, ou une fois désinstallée : la première trouvée, Spotify d'abord */
export function chosenMusicApp(): MusicApp | null {
  const { apps, searching_apps: searching } = state.music;
  const wanted = state.globalProfile.music_app;
  const chosen = apps.find((app) => app.id === wanted);
  // Pas encore trouvée : ne pas en proposer une autre à sa place
  if (!chosen && wanted && searching) return null;
  return chosen || apps[0] || null;
}

/** Spotify reste derrière Vesper, qui a ses playlists. Les autres passent devant : la musique s'y choisit */
function openMusicApp() {
  const app = chosenMusicApp();
  if (!app) return;
  const inFront = app.id !== SPOTIFY;
  const withPad = inFront && state.usingPad;
  const title = t('music.opening_app', { name: app.name });
  showToast(title, false, { kind: 'music', title, body: withPad ? pointerHelpText() : '' });
  return musicCommand('music_open', { appId: app.id, withPad });
}

const MUSIC_ICONS = {
  play: '<svg viewBox="0 0 24 24" fill="currentColor" aria-hidden="true"><path d="M8 5.5v13a1 1 0 0 0 1.5.86l10.5-6.5a1 1 0 0 0 0-1.72L9.5 4.64A1 1 0 0 0 8 5.5z"/></svg>',
  pause: '<svg viewBox="0 0 24 24" fill="currentColor" aria-hidden="true"><rect x="6" y="5" width="4.2" height="14" rx="1.2"/><rect x="13.8" y="5" width="4.2" height="14" rx="1.2"/></svg>',
  prev: '<svg viewBox="0 0 24 24" fill="currentColor" aria-hidden="true"><path d="M21 6.5v11a.8.8 0 0 1-1.25.66L12 13v4.5a.8.8 0 0 1-1.25.66l-8-5.5a.8.8 0 0 1 0-1.32l8-5.5A.8.8 0 0 1 12 6.5V11l7.75-5.16A.8.8 0 0 1 21 6.5z"/></svg>',
  next: '<svg viewBox="0 0 24 24" fill="currentColor" aria-hidden="true"><path d="M3 6.5v11a.8.8 0 0 0 1.25.66L12 13v4.5a.8.8 0 0 0 1.25.66l8-5.5a.8.8 0 0 0 0-1.32l-8-5.5A.8.8 0 0 0 12 6.5V11L4.25 5.84A.8.8 0 0 0 3 6.5z"/></svg>',
  volLow: '<svg viewBox="0 0 24 24" fill="currentColor" aria-hidden="true"><path d="M4 9.5h3l4-3.5v12l-4-3.5H4z"/></svg>',
  volHigh: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" aria-hidden="true"><path d="M4 9.5h3l4-3.5v12l-4-3.5H4z" fill="currentColor" stroke="none"/><path d="M15 9a4 4 0 0 1 0 6M17.5 6.5a7.5 7.5 0 0 1 0 11"/></svg>',
  note: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M9 18V5l11-2v13"/><circle cx="6" cy="18" r="3"/><circle cx="17" cy="16" r="3"/></svg>',
  lyrics: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M4 5.5A2.5 2.5 0 0 1 6.5 3h11A2.5 2.5 0 0 1 20 5.5v8a2.5 2.5 0 0 1-2.5 2.5H10l-4.5 4v-4h0A1.5 1.5 0 0 1 4 14.5z"/><path d="M8 8h8M8 11.5h5"/></svg>',
  playlists: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M3 6h13M3 12h13M3 18h8"/><path d="m16 15 5 3-5 3z" fill="currentColor" stroke="none"/></svg>'
};
let musicTimer: ReturnType<typeof setTimeout> | null = null;
let musicProgressTimer: ReturnType<typeof setTimeout> | null = null;

function currentMusicPositionMs() {
  const { now, syncedAt } = state.music;
  if (!now) return 0;
  let pos = now.position_ms || 0;
  if (now.playing && syncedAt) {
    pos += Math.max(0, Date.now() - syncedAt);
  }
  if (now.duration_ms > 0) pos = Math.min(pos, now.duration_ms);
  return pos;
}

// Le morceau en cours n'est suivi que lorsqu'il est affiché
function musicIsShown() {
  return (
    (state.quickMenu.open && (state.quickMenu.page === 'music' || Boolean(state.music.now))) ||
    state.settings.mode === 'music'
  );
}

export function isMusicPlayerCategory() {
  return state.settings.mode === 'music' && !state.settings.page && state.settings.category === 0;
}

function currentLyricsKey(now: NowPlaying | null) {
  if (!now || !now.title || !now.artist) return null;
  return `${now.artist}\0${now.title}\0${now.album || ''}`;
}

function lyricsBodyHtml() {
  const { music } = state;
  if (!music.now) return `<div class="lyrics-msg">${escapeHtml(t('music.nothing_playing'))}</div>`;
  if (music.lyricsLoading) return `<div class="lyrics-msg">${escapeHtml(t('music.lyrics_searching'))}</div>`;
  const data = music.lyricsData;
  if (!data || !data.found) {
    return `<div class="lyrics-msg">${escapeHtml(t('music.lyrics_not_found'))}<small>${escapeHtml(t('music.lyrics_not_found_sub'))}</small></div>`;
  }
  if (data.instrumental) {
    return `<div class="lyrics-msg">${escapeHtml(t('music.instrumental'))}</div>`;
  }
  if (Array.isArray(data.lines) && data.lines.length) {
    const pos = currentMusicPositionMs();
    let active = -1;
    for (let i = 0; i < data.lines.length; i++) {
      if (data.lines[i].time_ms <= pos + 180) active = i;
      else break;
    }
    music.activeLyricIndex = active;
    return data.lines
      .map((line, idx) => {
        const cls = ['lyric-line'];
        if (idx === active) cls.push('active');
        else if (idx < active) cls.push('past');
        if (!line.text) cls.push('empty');
        return `<div class="${cls.join(' ')}" data-lyric-idx="${idx}">${line.text ? escapeHtml(line.text) : '•••'}</div>`;
      })
      .join('');
  }
  if (data.plain) {
    return `<div class="lyrics-plain">${escapeHtml(data.plain)}</div>`;
  }
  return `<div class="lyrics-msg">${escapeHtml(t('music.lyrics_not_found'))}</div>`;
}

function renderLyricsPanel() {
  const el = document.getElementById('appleLyrics');
  if (!el) return;
  el.innerHTML = lyricsBodyHtml();
  scrollToActiveLyric('auto');
}

// Seul le panneau des paroles défile, jamais l'écran autour
export function scrollToActiveLyric(behavior: ScrollBehavior) {
  const panel = document.getElementById('appleLyrics');
  const line = panel && panel.querySelector<HTMLElement>('.lyric-line.active');
  if (!line) return;
  const offset = line.getBoundingClientRect().top - panel.getBoundingClientRect().top;
  panel.scrollTo({ top: panel.scrollTop + offset - (panel.clientHeight - line.offsetHeight) / 2, behavior });
}

function updateActiveLyricLine(posMs: number) {
  const { music } = state;
  if (!music.showLyrics || !isMusicPlayerCategory()) return;
  const data = music.lyricsData;
  if (!data || !Array.isArray(data.lines) || !data.lines.length) return;
  const container = document.getElementById('appleLyrics');
  if (!container) return;
  let active = -1;
  for (let i = 0; i < data.lines.length; i++) {
    if (data.lines[i].time_ms <= posMs + 180) active = i;
    else break;
  }
  const shown = music.activeLyricIndex;
  if (active === shown) return;
  // La position relue dans Windows peut reculer un peu : ne pas revenir une ligne en arrière pour ça
  if (active === shown - 1 && data.lines[shown] && data.lines[shown].time_ms - posMs < 900) return;
  music.activeLyricIndex = active;
  container.querySelectorAll<HTMLElement>('.lyric-line').forEach((el, idx) => {
    el.classList.toggle('active', idx === active);
    el.classList.toggle('past', idx < active);
  });
  if (active >= 0) scrollToActiveLyric('smooth');
  else {
    container.scrollTo({ top: 0, behavior: prefersReducedMotion() ? 'auto' : 'smooth' });
  }
}

export async function loadMusicLyrics(force: boolean) {
  const { music } = state;
  if (!music.showLyrics || !isMusicPlayerCategory() || !music.now) return;
  const key = currentLyricsKey(music.now);
  if (!key) {
    music.lyricsKey = null;
    music.lyricsData = null;
    music.lyricsLoading = false;
    renderLyricsPanel();
    return;
  }
  if (!force && key === music.lyricsKey && (music.lyricsData || music.lyricsLoading)) return;
  music.lyricsKey = key;
  music.lyricsData = null;
  music.lyricsLoading = true;
  music.activeLyricIndex = -1;
  renderLyricsPanel();
  if (!hasTauri) {
    music.lyricsLoading = false;
    renderLyricsPanel();
    return;
  }
  try {
    const res = await invokeBackend('music_lyrics', {
      title: music.now.title || '',
      artist: music.now.artist || '',
      album: music.now.album || '',
      durationMs: music.now.duration_ms || 0
    });
    if (music.lyricsKey !== key) return;
    music.lyricsData = res;
  } catch (_) {
    if (music.lyricsKey !== key) return;
    music.lyricsData = { found: false, instrumental: false, lines: [], plain: null };
  } finally {
    if (music.lyricsKey === key) {
      music.lyricsLoading = false;
      renderLyricsPanel();
    }
  }
}

function toggleLyricsView() {
  state.music.showLyrics = !state.music.showLyrics;
  keepInPage('vesper.music.lyrics', state.music.showLyrics ? '1' : '0');
  renderSettings();
  if (state.music.showLyrics) loadMusicLyrics(false);
  syncMusicProgressTicker();
}

function updateMusicProgressDom() {
  if (!musicIsShown()) {
    clearInterval(musicProgressTimer!);
    musicProgressTimer = null;
    return;
  }
  const { now } = state.music;
  if (!now) return;
  const pos = currentMusicPositionMs();
  const dur = now.duration_ms || 0;
  const pct = dur > 0 ? Math.min(100, (pos * 100) / dur) : 0;
  const posStr = formatTrackTime(pos);
  const durStr = dur > 0 ? formatTrackTime(dur) : '--:--';
  document.querySelectorAll<HTMLElement>('[data-music-fill]').forEach((el) => {
    el.style.width = `${pct}%`;
  });
  document.querySelectorAll<HTMLElement>('[data-music-pos]').forEach((el) => {
    el.textContent = posStr;
  });
  document.querySelectorAll<HTMLElement>('[data-music-dur]').forEach((el) => {
    el.textContent = durStr;
  });
  updateActiveLyricLine(pos);
}

export function syncMusicProgressTicker() {
  if (musicProgressTimer) {
    clearInterval(musicProgressTimer);
    musicProgressTimer = null;
  }
  if (musicIsShown() && state.music.now && state.music.now.playing) {
    const interval = state.music.showLyrics && isMusicPlayerCategory() ? 200 : 500;
    musicProgressTimer = setInterval(updateMusicProgressDom, interval);
  }
}

function applyMusicState(music: MusicState | null) {
  if (!music) return;
  const prevKey = currentLyricsKey(state.music.now);
  // La position avance toute seule : elle ne doit pas reconstruire l'écran, qui perdrait le défilement
  const shown = () =>
    JSON.stringify([state.music.installed, state.music.apps, state.music.searching_apps, state.music.now && { ...state.music.now, position_ms: 0 }, state.music.volume]);
  const before = shown();
  Object.assign(state.music, music);
  state.music.syncedAt = Date.now();
  const nextKey = currentLyricsKey(state.music.now);
  if (nextKey !== prevKey) {
    state.music.lyricsKey = null;
    state.music.lyricsData = null;
    state.music.activeLyricIndex = -1;
  }
  syncMusicProgressTicker();
  if (shown() === before) {
    updateMusicProgressDom();
    return;
  }
  renderHeader();
  if (state.quickMenu.open) renderQuickMenu();
  if (state.settings.mode === 'music') {
    if (isMusicPlayerCategory()) {
      renderSettings();
      if (state.music.showLyrics) loadMusicLyrics(false);
    } else {
      document.getElementById('settingsHead')!.innerHTML = settingsHeadHtml();
    }
  }
}

export async function refreshMusic() {
  clearTimeout(musicTimer!);
  if (!hasTauri) {
    syncMusicProgressTicker();
    return;
  }
  try {
    applyMusicState(await invokeBackend('music_state'));
  } catch (_) {}
  clearTimeout(musicTimer!);
  if (musicIsShown() || state.music.searching_apps) musicTimer = setTimeout(refreshMusic, 1500);
}

/** Les commandes qui rendent l'état de la musique */
type MusicCommand = { [K in keyof Commands]: Commands[K]['result'] extends MusicState | null ? K : never }[keyof Commands];

export async function musicCommand<K extends MusicCommand>(command: K, args?: Commands[K]['args']) {
  try {
    applyMusicState(await invokeBackend(command, args!));
  } catch (err) {
    showToast(String(err), true);
  }
}

export function nowPlayingHtml() {
  const { now } = state.music;
  if (!now) return '';
  const pos = currentMusicPositionMs();
  const dur = now.duration_ms || 0;
  const share = dur > 0 ? Math.min(100, (pos * 100) / dur) : 0;
  return `
    <div class="now-playing ${now.playing ? '' : 'is-paused'}">
      <span class="now-art">${now.art ? `<img src="${escapeHtml(now.art)}" alt="" />` : MUSIC_ICONS.note}</span>
      <div class="now-text">
        <strong>${escapeHtml(now.title || t('music.untitled'))}</strong>
        <span>${escapeHtml([now.artist, now.album].filter(Boolean).join(' · '))}</span>
        <div class="apple-progress compact">
          <div class="apple-bar"><i data-music-fill style="width:${share}%"></i></div>
          <div class="apple-times"><span data-music-pos>${formatTrackTime(pos)}</span><span data-music-dur>${dur > 0 ? formatTrackTime(dur) : '--:--'}</span></div>
        </div>
      </div>
    </div>`;
}

export function applePlayerHtml() {
  const { now, volume } = state.music;
  const app = chosenMusicApp();
  const focus = state.settings.zone === 'rows' ? state.settings.playerFocus || 'toggle' : null;
  if (!now) {
    return `
      <div class="apple-player empty">
        <div class="apple-deck">
          <div class="apple-art">${MUSIC_ICONS.note}</div>
          <div class="apple-info">
            <span class="apple-source">${escapeHtml(t('music.player_fallback'))}</span>
            <h3 class="apple-title">${escapeHtml(t('music.nothing_playing'))}</h3>
            <p class="apple-artist">${escapeHtml(t('music.empty_desc'))}</p>
            ${
              app
                ? `<div class="apple-empty-actions">
                    <button type="button" class="apple-open-btn ${focus === 'open' ? 'focused-row' : ''}" data-player-action="open">${escapeHtml(t('music.open_app', { name: app.name }))}</button>
                  </div>`
                : ''
            }
          </div>
        </div>
      </div>`;
  }
  const sourceName = now.app_name || t('quick.music');
  const pos = currentMusicPositionMs();
  const dur = now.duration_ms || 0;
  const share = dur > 0 ? Math.min(100, (pos * 100) / dur) : 0;
  const volHtml =
    volume == null
      ? ''
      : `
      <div class="apple-volume ${focus === 'volume' ? 'focused-row' : ''}" data-player-action="volume" role="slider" aria-label="${escapeHtml(t('music.volume_aria', { source: sourceName }))}" aria-valuemin="0" aria-valuemax="100" aria-valuenow="${volume}">
        <span class="apple-vol-icon">${MUSIC_ICONS.volLow}</span>
        <div class="apple-bar"><i style="width:${volume}%"></i></div>
        <span class="apple-vol-icon">${MUSIC_ICONS.volHigh}</span>
        <span class="apple-vol-val mono">${volume}\u00a0%</span>
      </div>`;
  const showLyrics = Boolean(state.music.showLyrics);
  return `
    <div class="apple-player ${now.playing ? '' : 'is-paused'} ${showLyrics ? 'has-lyrics' : ''}">
      <div class="apple-deck">
        <div class="apple-art">${now.art ? `<img src="${escapeHtml(now.art)}" alt="" />` : MUSIC_ICONS.note}</div>
        <div class="apple-info">
          <span class="apple-source">${escapeHtml(sourceName)}</span>
          <h3 class="apple-title">${escapeHtml(now.title || t('music.untitled'))}</h3>
          <p class="apple-artist">${escapeHtml(now.artist || '')}</p>
          ${now.album ? `<p class="apple-album">${escapeHtml(now.album)}</p>` : ''}
          <div class="apple-progress">
            <div class="apple-bar"><i data-music-fill style="width:${share}%"></i></div>
            <div class="apple-times"><span data-music-pos>${formatTrackTime(pos)}</span><span data-music-dur>${dur > 0 ? formatTrackTime(dur) : '--:--'}</span></div>
          </div>
          <div class="apple-controls">
            <button type="button" class="apple-btn ${focus === 'previous' ? 'focused-row' : ''}" data-player-action="previous" aria-label="${escapeHtml(t('music.prev_track'))}">${MUSIC_ICONS.prev}</button>
            <button type="button" class="apple-btn primary ${focus === 'toggle' ? 'focused-row' : ''}" data-player-action="toggle" aria-label="${escapeHtml(now.playing ? t('music.pause') : t('music.play'))}">${now.playing ? MUSIC_ICONS.pause : MUSIC_ICONS.play}</button>
            <button type="button" class="apple-btn ${focus === 'next' ? 'focused-row' : ''}" data-player-action="next" aria-label="${escapeHtml(t('music.next_track'))}">${MUSIC_ICONS.next}</button>
            <button type="button" class="apple-btn pill ${showLyrics ? 'active-toggle' : ''} ${focus === 'lyrics' ? 'focused-row' : ''}" data-player-action="lyrics" aria-label="${escapeHtml(t('music.lyrics'))}" aria-pressed="${showLyrics}">${MUSIC_ICONS.lyrics}<span>${escapeHtml(t('music.lyrics'))}</span></button>
          </div>
          ${volHtml}
        </div>
      </div>
      ${showLyrics ? `<div id="appleLyrics" class="apple-lyrics">${lyricsBodyHtml()}</div>` : ''}
    </div>`;
}

export function runApplePlayerAction(action: string | null) {
  if (action === 'open') {
    openMusicApp();
  } else if (action === 'lyrics') {
    toggleLyricsView();
  } else if (action === 'previous' || action === 'toggle' || action === 'next') {
    musicCommand('music_control', { action });
  }
}

export function handleApplePlayerNav(action: string) {
  const st = state.settings;
  const { now, volume } = state.music;
  if (!now) {
    if (action === 'left' || action === 'cancel') {
      st.zone = 'categories';
      renderSettings();
    } else if (action === 'confirm') {
      runApplePlayerAction('open');
    }
    return;
  }
  const order = ['previous', 'toggle', 'next', 'lyrics'];
  let cur = st.playerFocus || 'toggle';
  if (!order.includes(cur) && cur !== 'volume') cur = 'toggle';
  if (cur === 'volume') {
    if (action === 'left') musicCommand('music_volume', { delta: -VOLUME_STEP });
    else if (action === 'right') musicCommand('music_volume', { delta: VOLUME_STEP });
    else if (action === 'up') {
      st.playerFocus = 'toggle';
      renderSettings();
    } else if (action === 'cancel') {
      st.zone = 'categories';
      renderSettings();
    }
    return;
  }
  const idx = order.indexOf(cur);
  if (action === 'left') {
    if (idx > 0) {
      st.playerFocus = order[idx - 1];
      renderSettings();
    } else {
      st.zone = 'categories';
      renderSettings();
    }
  } else if (action === 'right') {
    if (idx < order.length - 1) {
      st.playerFocus = order[idx + 1];
      renderSettings();
    }
  } else if (action === 'down') {
    if (volume != null) {
      st.playerFocus = 'volume';
      renderSettings();
    }
  } else if (action === 'confirm') {
    runApplePlayerAction(cur);
  } else if (action === 'cancel') {
    st.zone = 'categories';
    renderSettings();
  }
}

export function getMusicItems(): QuickItem[] {
  const { now, volume, spotify_installed: hasSpotify } = state.music;
  const app = chosenMusicApp();
  const openFullPlayer = {
    label: t('music.player_and_lyrics'),
    sub: now ? t('music.synced_lyrics_sub', { source: now.app_name || t('quick.music') }) : t('music.player_and_playlists'),
    icon: MUSIC_ICONS.lyrics,
    run: () => openSettings('music', null, 0)
  };
  const playlists = {
    label: t('music.spotify_playlists'),
    sub: t('music.spotify_library'),
    icon: MUSIC_ICONS.playlists,
    run: () => openSettings('music', null, 1)
  };
  if (!now) {
    return [
      ...(app
        ? [
            {
              label: t('music.open_app', { name: app.name }),
              sub: t(app.id === SPOTIFY ? 'music.in_background' : 'music.in_front'),
              icon: MUSIC_ICONS.play,
              keepOpen: app.id === SPOTIFY,
              run: openMusicApp
            }
          ]
        : []),
      playlists
    ];
  }
  const sourceName = now.app_name || t('quick.music');
  const control = (action: string) => () => musicCommand('music_control', { action });
  return [
    {
      label: t('music.previous'),
      sub: t('music.previous_sub'),
      icon: MUSIC_ICONS.prev,
      transport: true,
      keepOpen: true,
      run: control('previous')
    },
    {
      label: now.playing ? t('music.pause') : t('music.play'),
      sub: now.playing ? t('music.playing_sub', { source: sourceName }) : t('music.paused_sub', { source: sourceName }),
      icon: now.playing ? MUSIC_ICONS.pause : MUSIC_ICONS.play,
      transport: true,
      primary: true,
      keepOpen: true,
      run: control('toggle')
    },
    {
      label: t('music.next'),
      sub: t('music.next_sub'),
      icon: MUSIC_ICONS.next,
      transport: true,
      keepOpen: true,
      run: control('next')
    },
    ...(volume == null
      ? []
      : [
          {
            label: t('music.volume_source', { source: sourceName }),
            sub: `${volume}\u00a0%`,
            icon: MUSIC_ICONS.volHigh,
            level: volume,
            adjust: (delta: number) => musicCommand('music_volume', { delta: delta * VOLUME_STEP }),
            setPercent: (pct: number) => {
              const cur = state.music.volume != null ? state.music.volume : 0;
              const delta = Math.round(pct) - cur;
              if (delta !== 0) musicCommand('music_volume', { delta });
            },
            keepOpen: true,
            run: () => {}
          }
        ]),
    openFullPlayer,
    ...(now.is_spotify || hasSpotify ? [playlists] : [])
  ];
}

export async function loadMusicScreen() {
  if (!hasTauri) return;
  const { music } = state;
  refreshMusic();
  try {
    music.account = await invokeBackend('spotify_account');
    if (state.settings.mode === 'music') refreshSettings();
    if (!music.account!.connected) return;
    music.loading = true;
    refreshMusicSettings();
    music.playlists = await invokeBackend('spotify_playlists');
    music.account!.error = null;
  } catch (err) {
    if (music.account) music.account.error = String(err);
  } finally {
    music.loading = false;
    refreshMusicSettings();
  }
}

function refreshMusicSettings() {
  if (state.settings.mode === 'music' || ['services', 'service-spotify'].includes(state.settings.page!)) refreshSettings();
}

/** Spotify est-il relié ? Pour les pages qui le disent sans être celle de la musique */
export async function loadMusicAccount() {
  if (!hasTauri) return;
  state.music.account = await invokeBackend('spotify_account').catch(() => null);
  refreshMusicSettings();
}

async function connectSpotify() {
  const { music } = state;
  if (music.connecting) {
    await invokeBackend('spotify_cancel');
    return;
  }
  music.connecting = true;
  refreshMusicSettings();
  showToast(t('music.connect_browser'), false, { kind: 'music' });
  try {
    music.account = await invokeBackend('spotify_connect');
    showToast(t('music.spotify_connected'), false, { kind: 'music' });
  } catch (err) {
    showToast(String(err), true);
  } finally {
    music.connecting = false;
    refreshMusicSettings();
  }
  if (music.account && music.account.connected) await loadMusicScreen();
}

async function playPlaylist(playlist: Playlist) {
  sayDone(t('music.playing_playlist', { name: playlist.name }));
  await musicCommand('spotify_play', { uri: playlist.uri });
  if (Array.isArray(state.music.playlists)) {
    state.music.playlists = [
      playlist,
      ...state.music.playlists.filter((p) => p.uri !== playlist.uri)
    ];
    refreshMusicSettings();
  }
}

export function spotifyText() {
  const { account } = state.music;
  if (account?.connected) return account.name || t('music.connected');
  return account?.client_id ? t('music.saved') : t('profile.not_connected');
}

/** L'identifiant à créer chez Spotify n'apparaît qu'ici, pour qui l'a cherché */
export function getSpotifyPage(): SettingsCategory {
  const { account, connecting } = state.music;
  const connected = Boolean(account && account.connected);
  const rows: SettingsRow[] = [
    {
      label: t('music.client_id'),
      hint: t('music.client_id_hint'),
      text: account && account.client_id ? t('music.saved') : t('music.none'),
      input: {
        current: (account && account.client_id) || '',
        maxLength: 32,
        note: t('music.client_id_note', { uri: (account && account.redirect_uri) || '' }),
        save: async (value) => {
          state.music.account = await invokeBackend('spotify_set_client_id', { id: value });
          state.music.playlists = null;
        }
      }
    }
  ];
  if (account && account.client_id && !connected) {
    rows.push({
      label: connecting ? t('music.cancel_connect') : t('music.connect'),
      hint: connecting ? t('music.waiting_browser') : t('music.connect_hint'),
      run: connectSpotify
    });
  }
  if (connected) {
    rows.push({
      label: t('music.disconnect'),
      hint: account!.name ? t('music.connected_as', { name: account!.name }) : t('music.connected'),
      danger: true,
      run: async () => {
        state.music.account = await invokeBackend('spotify_disconnect');
        state.music.playlists = null;
        renderSettings();
      }
    });
  }
  return { id: 'service-spotify', label: 'Spotify', rows };
}

function musicAppRow(): SettingsRow {
  return {
    id: 'music_app',
    label: t('music.app'),
    hint: t('music.app_hint'),
    value: chosenMusicApp()?.id,
    options: state.music.apps.map((app) => ({
      value: app.id,
      label: app.name,
      sub: t(app.id === SPOTIFY ? 'music.in_background' : 'music.in_front')
    })),
    set: (id: string) => {
      state.globalProfile.music_app = id;
    }
  };
}

export function getMusicSettings(): SettingsCategory[] {
  const { account, playlists, loading } = state.music;
  const connected = Boolean(account && account.connected);
  const note = !connected
    ? t('music.connect_note')
    : account!.error || (loading && !playlists ? t('music.playlists_searching') : playlists && !playlists.length ? t('music.playlists_empty') : '');
  const accountRows: SettingsRow[] = [
    {
      id: 'spotify',
      label: 'Spotify',
      hint: t('services.spotify'),
      text: spotifyText(),
      page: true,
      run: () => openSettingsPage('service-spotify')
    }
  ];
  return [
    { label: t('music.cat.player'), player: true, rows: [] },
    {
      label: t('music.cat.playlists'),
      note,
      rows: ((connected && playlists) || []).map((p) => ({
        label: p.name,
        hint: [
          p.owner,
          p.tracks
            ? tCount(p.tracks, 'music.tracks_one', 'music.tracks_many')
            : ''
        ]
          .filter(Boolean)
          .join(' · '),
        cover: p.image || '',
        run: () => playPlaylist(p)
      }))
    },
    ...(state.music.apps.length ? [{ label: t('music.cat.app'), rows: [musicAppRow()] }] : []),
    { label: t('music.cat.account'), rows: accountRows }
  ];
}
