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
import { LOCK_ICON, codeRows, hasCode, openPad, padAction, padHtml } from './player-code.js';
import { lockPlayer, lockedGuide, lockedPowerAction, lockedPowerHtml, unlocked } from './player-lock.js';
import { prefersReducedMotion, savePrefs } from './prefs.js';
import { openMenuFromGame } from './quick-menu.js';
import { openSettings, renderSettings } from './settings.js';
import { OWNER, hasTauri, rememberProfile, state } from './state.js';
import { applyTheme } from './theme.js';
import type { PadHint, PlayerLooks, SettingsRow } from './types.js';
import type { PersistedState } from './backend-types.js';

const looks = ({ id, name, color, avatar, theme, look, code }: PlayerLooks) => ({ id, name, color, avatar: avatar || null, theme: theme || null, look: look || null, ...(code && { code }) });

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

/** Celui qui a un code doit d'abord le taper. Celui qui joue déjà reste, sauf si Vesper est verrouillé */
export async function switchPlayer(id: string) {
  const isNew = id !== state.profile.id;
  if ((isNew || state.locked) && hasCode(state.players.find((p) => p.id === id))) {
    openPad(id);
    return;
  }
  if (isNew || state.locked) enter(isNew ? await invokeBackend('switch_player', { id }) : null);
  else {
    closeWho();
    renderStage();
  }
}

/** Le profil s'ouvre. `kept` : quelqu'un avait dit son code oublié */
export function enter(settings: PersistedState | null, kept = false) {
  const over = state.who?.over;
  applyPlayers(settings);
  closeWho();
  loadMoments();
  playProfileTransition(state.profile);
  const greeting = t('players.hello', { name: state.profile.name });
  showToast(greeting, false, { kind: 'success', title: greeting, ...(kept && { body: t('players.code_kept') }) });
  renderStage();
  if (state.settings.mode) renderSettings();
  unlocked();
  if (over) openMenuFromGame(over);
}

export const ownerName = () => state.players.find((p) => p.id === OWNER)?.name || t('profile.default_name');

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
        lockPlayer(); // le premier joueur prend la place, et il a peut-être un code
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
    ...codeRows(),
    ...(state.profile.id !== OWNER
      ? [{ label: t('players.remove_label', { name: state.profile.name }), danger: true, run: () => removePlayer(state.profile) }]
      : [])
  ];
}

/* « Qui joue ? » */

// Ajouter un joueur ouvre les Réglages du profil : pas tant qu'il est verrouillé
const choices = (): Pick<PlayerLooks, 'id' | 'name'>[] => [...state.players, ...(state.locked ? [] : [{ id: 'add', name: t('header.add') }])];

export function openWho() {
  if (state.locked) return;
  state.who = { index: Math.max(0, state.players.findIndex((p) => p.id === state.profile.id)), pad: null, power: null, over: null };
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
      ${hasCode(player as PlayerLooks) ? `<i class="who-lock" role="img" aria-label="${escapeHtml(t('players.code_locked'))}">${LOCK_ICON}</i>` : ''}
      <strong>${escapeHtml(player.name)}</strong>
    </button>`;
}

function listHtml() {
  const { over } = state.who!;
  const leave: PadHint = !state.locked
    ? ['cancel', t('players.stay_as', { name: escapeHtml(state.profile.name) })]
    : over
      ? ['cancel', t(over.desktop_overlay ? 'players.back_to_desktop' : 'quick.resume_game')]
      : ['menu', t('quick.power')];
  return `<h1>${escapeHtml(t('common.who_plays'))}</h1>
    <div class="who-list">${choices().map(whoCardHtml).join('')}</div>
    <footer>${padHintsHtml([['confirm', t('settings.choose')], leave])}</footer>`;
}

export function renderWho() {
  const el = document.getElementById('whoScreen');
  const { pad, power } = state.who!;
  el!.classList.add('open');
  el!.classList.toggle('is-locked', state.locked);
  el!.innerHTML = power ? lockedPowerHtml(power.index) : pad ? padHtml(pad) : listHtml();
  refreshGlyphs();
}

function applyWhoFocus() {
  const cards = document.querySelectorAll<HTMLElement>('#whoScreen [data-who]');
  cards.forEach((card, i) => card.classList.toggle('focused-row', i === state.who!.index));
}

export function handleWhoClick(e: MouseEvent) {
  const at = (name: string) => (e.target as HTMLElement).closest<HTMLElement>(`[data-${name}]`)?.getAttribute(`data-${name}`);
  const chosen = at('who') ?? at('key') ?? at('who-power');
  if (chosen != null) whoAction('confirm', Number(chosen));
}

export async function whoAction(action: string, chosenIndex?: number) {
  const { pad, power, over } = state.who!;
  const index = chosenIndex ?? state.who!.index;
  if (state.locked && (action === 'menu' || (action === 'cancel' && over && !pad && !power))) {
    lockedGuide();
    return;
  }
  if (power) return lockedPowerAction(action, chosenIndex);
  if (pad) return padAction(action, chosenIndex);
  const list = choices();
  if (action === 'left' || action === 'right') {
    state.who!.index = Math.max(0, Math.min(list.length - 1, index + (action === 'right' ? 1 : -1)));
    applyWhoFocus();
  } else if (action === 'cancel') {
    if (!state.locked) closeWho();
  } else if (action === 'confirm') {
    const chosen = list[index];
    if (chosen.id === 'add') {
      closeWho();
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
