/* Joueurs de ce PC : « Qui joue ? », changer, ajouter, supprimer */
import { flashPlayerLightbar, refreshDualSenseLightbar } from './ambilight.js';
import { emptyLayout } from './arrange.js';
import { invokeBackend } from './backend.js';
import { openConfirmModal } from './confirm.js';
import { PROFILE_COLORS, inkOn } from './constants.js';
import { padHintsHtml } from './controller-help.js';
import { playSound, refreshGlyphs, showToast } from './feedback.js';
import { escapeHtml, safeColor } from './format.js';
import { applyGameMeta } from './game-meta.js';
import { avatarHtml } from './header.js';
import { renderStage } from './home.js';
import { t } from './i18n.js';
import { askForSquares, lookFromPrefs, showLook, usualLook } from './look.js';
import { loadMoments } from './moments.js';
import { refreshSky } from './planets.js';
import { prefersReducedMotion, savePrefs } from './prefs.js';
import { openSettings, renderSettings } from './settings.js';
import { OWNER, hasTauri, rememberProfile, state } from './state.js';
import { applyTheme } from './theme.js';
import type { PlayerLooks, SettingsRow } from './types.js';
import type { PersistedState } from './backend-types.js';

const looks = ({ id, name, color, avatar, theme, look }: PlayerLooks) => ({ id, name, color, avatar: avatar || null, theme: theme || null, look: look || null });

/** Avant la boutique, l'apparence était celle du PC : chaque joueur la reçoit, et rien ne change à l'écran */
function giveLooks() {
  const same = { ...lookFromPrefs(), theme: null };
  for (const player of state.players.filter((p) => !p.look)) {
    player.look = { ...same };
    invokeBackend('save_player', { player: looks(player) }).catch(() => {});
  }
}

/** Réglages lus ou changés : qui joue, et ce qui lui appartient */
export function applyPlayers(settings: PersistedState | null) {
  if (!settings) return;
  const before = state.profile.id;
  state.players = (settings.players || []).map(looks);
  if (state.players.length) giveLooks();
  const id = settings.active_player || OWNER;
  const active = state.players.find((p) => p.id === id);
  if (active) {
    state.profile = { ...active };
    rememberProfile();
  } else if (hasTauri) {
    // Première fois : le profil gardé par la page devient le premier joueur
    state.profile.id = OWNER;
    state.profile.look = state.profile.look || lookFromPrefs();
    state.players = [looks(state.profile), ...state.players];
    invokeBackend('save_player', { player: looks(state.profile) }).catch(() => {});
  }
  if (state.profile.look) {
    showLook(state.profile.look);
    savePrefs();
    askForSquares();
  }
  state.favoriteGameIds = settings.favorite_game_ids || [];
  state.collections = settings.collections || [];
  state.layout = { ...emptyLayout(), ...settings.layout };
  state.arrange = null;
  applyGameMeta(settings);
  if (state.profile.id !== before) {
    state.moments = {};
    state.homeRowId = null;
    state.rowIndexes = {};
    state.selectedIndex = 0;
    refreshSky();
  }
  applyTheme();
  if (typeof document !== 'undefined') {
    document.documentElement.style.setProperty('--profile-ink', inkOn(safeColor(state.profile.color)));
  }
  refreshDualSenseLightbar();
}

let profileVeilTimer: ReturnType<typeof setTimeout> | null = null;

/** Bref voile teinté à la couleur du joueur, accord de son thème et flash DualSense */
export function playProfileTransition(profile: PlayerLooks) {
  if (!profile) return;
  const color = safeColor(profile.color || PROFILE_COLORS[0].value);
  playSound('open');
  flashPlayerLightbar(color);
  if (typeof document === 'undefined' || prefersReducedMotion()) return;
  let veil = document.getElementById('profileVeil');
  if (!veil) {
    veil = document.createElement('div');
    veil.id = 'profileVeil';
    veil.className = 'profile-veil';
    veil.setAttribute('aria-hidden', 'true');
    document.body.appendChild(veil);
  }
  veil.style.setProperty('--profile-color', color);
  veil.classList.remove('active');
  void veil.offsetWidth;
  veil.classList.add('active');
  clearTimeout(profileVeilTimer!);
  profileVeilTimer = setTimeout(() => {
    profileVeilTimer = null;
    veil.classList.remove('active');
  }, 420);
  if (profileVeilTimer && typeof profileVeilTimer.unref === 'function') profileVeilTimer.unref();
}

export async function switchPlayer(id: string) {
  if (id !== state.profile.id) {
    applyPlayers(await invokeBackend('switch_player', { id }));
    loadMoments();
    playProfileTransition(state.profile);
    const greeting = t('players.hello', { name: state.profile.name });
    showToast(greeting, false, { kind: 'success', title: greeting });
  }
  renderStage();
}

async function addPlayer(name: string) {
  if (!name) return;
  const used = state.players.map((p) => p.color);
  const color = (PROFILE_COLORS.find((c) => !used.includes(c.value)) || PROFILE_COLORS[0]).value;
  const id = `p-${Date.now().toString(36)}`;
  await invokeBackend('save_player', { player: { id, name, color, avatar: null, theme: null, look: usualLook() } });
  await switchPlayer(id);
}

function removePlayer(player: PlayerLooks) {
  openConfirmModal({
    title: t('players.remove_title', { name: player.name }),
    message: t('players.remove_message'),
    confirmLabel: t('common.delete'),
    onConfirm: async () => {
      try {
        applyPlayers(await invokeBackend('remove_player', { id: player.id }));
        renderStage();
        if (state.settings.mode) renderSettings();
      } catch (err) {
        showToast(String(err), true);
      }
    }
  });
}

export function getPlayerRows(): SettingsRow[] {
  const others = state.players.filter((p) => p.id !== state.profile.id);
  return [
    ...others.map((p) => ({
      label: p.name,
      hint: t('players.switch_hint'),
      run: async () => {
        await switchPlayer(p.id);
        if (state.settings.mode) renderSettings();
      }
    })),
    {
      id: 'add-player',
      label: t('players.add'),
      hint: t('players.add_hint'),
      input: { current: '', maxLength: 24, note: t('players.add_note'), save: addPlayer }
    },
    ...(others.length ? [{ label: t('players.who_screen'), hint: t('players.who_screen_hint'), run: openWho }] : []),
    ...(state.profile.id !== OWNER
      ? [{ label: t('players.remove_label', { name: state.profile.name }), danger: true, run: () => removePlayer(state.profile) }]
      : [])
  ];
}

/* « Qui joue ? » */

const choices = (): Pick<PlayerLooks, 'id' | 'name'>[] => [...state.players, { id: 'add', name: t('header.add') }];

export function openWho() {
  state.who = { index: Math.max(0, state.players.findIndex((p) => p.id === state.profile.id)) };
  renderWho();
}

export function closeWho() {
  state.who = null;
  document.getElementById('whoScreen')!.classList.remove('open');
}

function whoCardHtml(player: Pick<PlayerLooks, 'id' | 'name'> & Partial<PlayerLooks>, index: number) {
  const isNew = player.id === 'add';
  const bg = safeColor(player.color || PROFILE_COLORS[0].value);
  const color = isNew ? '' : `style="background:${bg};color:${inkOn(bg)}"`;
  return `<button type="button" class="who-card ${index === state.who!.index ? 'focused-row' : ''}" data-who="${index}" tabindex="-1">
      <span class="settings-avatar" ${color}>${isNew ? '+' : avatarHtml(player as PlayerLooks)}</span>
      <strong>${escapeHtml(player.name)}</strong>
    </button>`;
}

function renderWho() {
  const el = document.getElementById('whoScreen');
  el!.classList.add('open');
  el!.innerHTML = `<h1>${escapeHtml(t('common.who_plays'))}</h1>
    <div class="who-list">${choices().map(whoCardHtml).join('')}</div>
    <footer>${padHintsHtml([
      ['confirm', t('settings.choose')],
      ['cancel', t('players.stay_as', { name: escapeHtml(state.profile.name) })]
    ])}</footer>`;
  refreshGlyphs();
}

function applyWhoFocus() {
  const cards = document.querySelectorAll<HTMLElement>('#whoScreen [data-who]');
  cards.forEach((card, i) => card.classList.toggle('focused-row', i === state.who!.index));
}

export async function whoAction(action: string, index = state.who!.index) {
  const list = choices();
  if (action === 'left' || action === 'right') {
    state.who!.index = Math.max(0, Math.min(list.length - 1, index + (action === 'right' ? 1 : -1)));
    applyWhoFocus();
  } else if (action === 'cancel') closeWho();
  else if (action === 'confirm') {
    const chosen = list[index];
    closeWho();
    if (chosen.id === 'add') {
      openSettings('profile', 'add-player');
      return;
    }
    try {
      await switchPlayer(chosen.id);
      if (state.settings.mode) renderSettings();
    } catch (err) {
      showToast(String(err), true);
    }
  }
}
