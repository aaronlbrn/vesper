/* Profil et succès */
import { invokeBackend } from './backend.js';
import { PROFILE_COLORS, inkOn } from './constants.js';
import { showToast } from './feedback.js';
import { escapeHtml, formatUnlockDate, safeColor } from './format.js';
import { refreshGalaxy } from './galaxy.js';
import { compareText } from './games.js';
import { openGameHub, renderGameHub } from './game-hub.js';
import { avatarChoices, avatarHtml, renderHeader } from './header.js';
import { refreshGameFacts } from './home.js';
import { getIntlLocale, t, tCount } from './i18n.js';
import { importAvatar } from './picture.js';
import { refreshSky } from './planets.js';
import { getPlayTimeRows } from './play-time.js';
import { getPlayerRows } from './players.js';
import {
  bannerHtml,
  emptyCategory,
  goTo,
  lookRows,
  overviewCategory,
  pickCategory,
  askAway,
  playSomethingRow,
  showcaseHtml,
  wallCategory
} from './profile-home.js';
import { closeSettings, leaveSettings, openSettingsPage, refreshSettings, renderSettings } from './settings.js';
import { hasTauri, saveProfile, state } from './state.js';
import type { ProgressLike, SettingsCategory, SettingsRow, SettingsView } from './types.js';
import type { Achievement, GameProgress, Overview } from './backend-types.js';

let achievementsRequest = 0;

// D'abord ce qui est sur le PC, puis ce qui vient d'internet
export async function loadAchievements() {
  if (!hasTauri) return;
  const request = ++achievementsRequest;
  try {
    for (const online of [false, true]) {
      const overview = await invokeBackend('achievements_overview', { online });
      if (request !== achievementsRequest) return;
      state.achievements = overview;
      refreshGameFacts();
      if (state.gameHub.open) renderGameHub();
      if (state.settings.mode === 'profile') refreshSettings();
      refreshGalaxy();
    }
  } catch (err) {
    if (state.settings.mode === 'profile') showToast(String(err), true);
  }
  refreshSky();
}

/** Un jeu n'est terminé à 100 % que si son total de succès est connu (> 0) et tous débloqués */
export const isPlatinumProgress = (progress: Pick<GameProgress, 'unlocked' | 'total'> | null | undefined) =>
  Boolean(progress && progress.total > 0 && progress.unlocked >= progress.total);

function syncProgressFromList(progress: GameProgress | null | undefined, list: Achievement[]) {
  if (!progress || !list.length) return;
  const total = list.length;
  const unlocked = list.filter((a) => a.unlocked).length;
  const percent = Math.floor((unlocked * 100) / total);
  if (progress.total === total && progress.unlocked === unlocked && progress.percent === percent) return;
  progress.total = total;
  progress.unlocked = unlocked;
  progress.percent = percent;
  refreshGameFacts();
  if (state.gameHub.open) renderGameHub();
  refreshGalaxy();
}

/** Les trois succès les plus faciles qui restent à débloquer. Les secrets le restent */
export async function nextAchievements(key: string) {
  try {
    const raw = await invokeBackend('game_achievements', { key });
    const list = Array.isArray(raw) ? raw : [];
    const progress = ((state.achievements && state.achievements.games) || []).find((g) => g.key === key);
    syncProgressFromList(progress, list);
    return list
      .filter((a) => !a.unlocked && !a.hidden)
      .sort((a, b) => (b.rarity || 0) - (a.rarity || 0))
      .slice(0, 3);
  } catch (_) {
    return [];
  }
}

export function achievementsOfGame(gameId: string) {
  const matches = ((state.achievements && state.achievements.games) || []).filter((g) => g.library_id === gameId);
  if (matches.length <= 1) return matches[0] || null;
  return matches.sort(
    (a, b) =>
      Number(b.total > 0) - Number(a.total > 0) ||
      b.unlocked - a.unlocked ||
      b.total - a.total ||
      b.last_unlock - a.last_unlock
  )[0];
}

function achievementGameRow(progress: GameProgress): SettingsRow {
  const game = state.games.find((g) => g.id === progress.library_id);
  return {
    label: progress.title,
    poster: (game && game.cover_data_url) || progress.image || '',
    progress,
    run: () => openAchievements(progress)
  };
}

/** L'ordre des boutiques dans les succès. Les autres suivent, de A à Z, puis les jeux rétro */
const ACHIEVEMENT_STORES = ['Steam', 'Xbox', 'EA', 'Epic Games', 'GOG', 'Ubisoft', 'PlayStation'];
const RETRO = 'RetroAchievements';
/** Les noms que Playnite donne aux mêmes boutiques */
const STORE_ALIASES: Record<string, string> = { epic: 'Epic Games', origin: 'EA', uplay: 'Ubisoft', psn: 'PlayStation' };

/** Pour un jeu rétro, `source` est sa console */
function achievementStore({ key, source }: GameProgress) {
  if (key.startsWith('retro:')) return RETRO;
  const name = source.toLowerCase();
  return STORE_ALIASES[name] || ACHIEVEMENT_STORES.find((store) => store.toLowerCase() === name) || source;
}

/** Une partie par boutique, les jeux de A à Z dans chacune */
function achievementGameRows(games: GameProgress[]): SettingsRow[] {
  const stores = new Map<string, GameProgress[]>();
  for (const game of games) {
    const store = achievementStore(game);
    stores.set(store, [...(stores.get(store) || []), game]);
  }
  const rank = (store: string) => (store === RETRO ? Infinity : ACHIEVEMENT_STORES.indexOf(store) + 1 || ACHIEVEMENT_STORES.length + 1);
  return [...stores]
    .sort(([a], [b]) => (rank(a) === rank(b) ? compareText(a, b) : rank(a) - rank(b)))
    .flatMap(([store, list]) =>
      list
        .sort((a, b) => compareText(a.title, b.title))
        .map((game, i) => ({ ...achievementGameRow(game), hint: store === RETRO ? game.source : '', ...(i ? {} : { group: store }) }))
    );
}

/** Le temps d'un jeu ouvre sa Fiche. Pas installé, il n'en a pas : on peut l'installer ou le mettre sur le mur */
const openHubFrom = (row: SettingsRow): SettingsRow => ({
  ...row,
  run: () => {
    const game = row.game!;
    if (!state.games.includes(game)) {
      askAway(game);
      return;
    }
    closeSettings();
    openGameHub(game.id);
  }
});

export function getProfileSettings(): SettingsCategory[] {
  if (state.settings.pick) return [pickCategory()];
  const data = state.achievements;
  const games = data ? data.games : [];
  const loading = data ? '' : t('profile.ach_loading');
  const account: SettingsRow = { id: 'add-account', label: t('profile.add_account'), hint: t('profile.add_account_hint'), run: () => goTo('accounts') };
  const recent = { id: 'recent', label: t('profile.recent_achievements') };
  const byGame = { id: 'achievements', label: t('profile.achievements_by_game') };
  const playTime = { id: 'playtime', label: t('profile.playtime') };
  const played = getPlayTimeRows();
  return [
    overviewCategory(),
    wallCategory(),
    data && data.recent.length
      ? {
          ...recent,
          rows: data.recent.map((a) => ({
            label: a.title,
            hint: [a.game_title, a.description].filter(Boolean).join(' · '),
            icon: a.icon || '',
            text: formatUnlockDate(a.unlocked_at),
            run: () => {
              const progress = games.find((g) => g.key === a.game_key);
              if (progress) openAchievements(progress);
              else goTo('achievements');
            }
          }))
        }
      : emptyCategory(recent, loading || t('profile.recent_ach_empty'), account),
    games.length
      ? { ...byGame, rows: achievementGameRows(games) }
      : emptyCategory(byGame, loading || t('profile.ach_by_game_empty'), account),
    played.length
      ? { ...playTime, note: t('profile.playtime_note'), rows: played.map(openHubFrom) }
      : emptyCategory(playTime, t('profile.playtime_empty'), playSomethingRow()),
    { id: 'players', label: t('profile.players'), note: t('profile.players_note'), rows: getPlayerRows() },
    { id: 'accounts', label: t('profile.accounts'), rows: getAccountRows() },
    {
      id: 'identity',
      label: t('profile.customize'),
      note: t('profile.identity_note'),
      rows: [
        ...lookRows(),
        {
          id: 'avatar',
          label: t('profile.avatar'),
          hint: t('profile.avatar_hint'),
          artwork: 'avatar',
          images: avatarChoices,
          choose: async (image) => {
            let { value } = image;
            if (value === 'import') {
              try {
                const id = await importAvatar();
                if (!id) return;
                value = `own:${id}`;
              } catch (err) {
                showToast(String(err), true);
                return;
              }
            }
            state.profile.avatar = value;
            saveProfile();
            renderHeader();
            if (state.settings.mode) renderSettings();
          }
        },
        {
          label: t('profile.name'),
          text: state.profile.name,
          input: {
            current: state.profile.name,
            maxLength: 24,
            note: t('profile.name_note'),
            save: (name: string) => {
              state.profile.name = name || t('profile.default_name');
              saveProfile();
            }
          }
        },
        {
          label: t('profile.color'),
          hint: t('profile.color_hint'),
          value: state.profile.color,
          options: PROFILE_COLORS.map((c) => ({ value: c.value, label: c.name, color: c.value })),
          set: (value: string) => {
            state.profile.color = value;
            if (typeof document !== 'undefined') {
              document.documentElement.style.setProperty('--profile-ink', inkOn(safeColor(value)));
            }
          }
        }
      ]
    }
  ];
}

/** Ce qui se lit sans rien demander, puis les services à relier, chacun derrière sa ligne */
function getAccountRows(): SettingsRow[] {
  const data = state.achievements || ({} as Partial<Overview>);
  const rows: SettingsRow[] = [
    {
      label: 'Steam',
      hint: t('profile.steam_hint'),
      text: data.steam_found ? t('profile.connected') : t('profile.not_found')
    },
    {
      label: 'GOG Galaxy',
      hint: t('profile.galaxy_hint'),
      text: data.galaxy_found ? t('profile.connected') : t('profile.not_found')
    }
  ];
  if (state.playniteInstalled || data.playnite_found) {
    rows.push({
      label: 'Playnite Achievements',
      hint: t('profile.playnite_hint'),
      text: data.playnite_found ? t('profile.connected') : t('profile.playnite_not_found')
    });
  }
  return [...rows, ...getAchievementServiceRows().map((row, i) => (i ? row : { ...row, group: t('settings.cat.services') }))];
}

const eaStatus = () => (state.eaAccount.session ? state.eaAccount.name || t('profile.connected') : t('profile.not_connected'));

/** Celui qu'on a choisi, sinon celui du lanceur Epic, trouvé sans rien demander */
function epicStatus() {
  const { account_id: typed, off } = state.epicAccount;
  const { epic_launcher_id: launcher, epic_error: error } = state.achievements || ({} as Partial<Overview>);
  const id = off ? '' : typed || launcher || '';
  return {
    id,
    text: id ? `${id.slice(0, 8)}…` : t('profile.not_connected'),
    hint: error || t(id && id === launcher ? 'profile.epic_found_hint' : 'profile.epic_hint'),
    canUseLauncher: Boolean(launcher && id !== launcher)
  };
}

/** Une ligne par service qui demande un compte : elle dit à quoi il sert, et sa page demande la clé */
export function getAchievementServiceRows(): SettingsRow[] {
  const data = state.achievements || ({} as Partial<Overview>);
  const { user, api_key: key } = state.retroAccount;
  const epic = epicStatus();
  const row = (id: string, label: string, hint: string, text: string): SettingsRow => ({ id, label, hint, text, page: true, run: () => openSettingsPage(id) });
  return [
    row('service-xbox', 'Xbox', data.xbox_error || t('services.xbox'), data.xbox_gamertag || (state.xboxAccount?.api_key ? t('profile.key_saved') : t('profile.not_connected'))),
    row('service-epic', 'Epic Games', epic.hint, epic.text),
    row('service-ea', 'EA', data.ea_error || t('profile.ea_hint'), eaStatus()),
    row('service-retro', 'RetroAchievements', data.retro_error || t('profile.retro_hint'), user && key ? user : t('profile.not_connected'))
  ];
}

export function getAchievementServicePages(): SettingsCategory[] {
  const data = state.achievements || ({} as Partial<Overview>);
  const { user, api_key: key } = state.retroAccount;
  const xboxKey = state.xboxAccount?.api_key || '';
  const epic = epicStatus();
  return [
    {
      id: 'service-xbox',
      label: 'Xbox',
      rows: [
        {
          label: 'Xbox (OpenXBL)',
          hint: data.xbox_error || t('profile.xbox_hint'),
          text: data.xbox_gamertag || (xboxKey ? t('profile.key_saved') : t('profile.not_connected')),
          input: { secret: true, hasSaved: Boolean(xboxKey), current: '', note: t('profile.xbox_key_note'), save: (value) => saveXboxAccount(value) }
        }
      ]
    },
    {
      id: 'service-epic',
      label: 'Epic Games',
      rows: [
        {
          label: t('profile.epic_id'),
          hint: epic.hint,
          text: epic.text,
          input: { current: epic.id, maxLength: 32, note: t('profile.epic_note'), save: (value) => saveEpicAccount(value) }
        },
        ...(epic.canUseLauncher ? [{ label: t('profile.epic_use_launcher'), run: () => changeEpicAccount(null) }] : []),
        ...(epic.id ? [{ label: t('profile.epic_sign_out'), danger: true, run: () => changeEpicAccount('') }] : [])
      ]
    },
    {
      id: 'service-ea',
      label: 'EA',
      note: t('profile.ea_note'),
      rows: [
        { label: t('profile.ea_sign_in'), hint: data.ea_error || t('profile.ea_sign_in_hint'), text: eaStatus(), run: signInToEa },
        ...(state.eaAccount.session ? [{ label: t('profile.ea_sign_out'), danger: true, run: signOutOfEa }] : [])
      ]
    },
    {
      id: 'service-retro',
      label: 'RetroAchievements',
      rows: [
        {
          label: 'RetroAchievements',
          hint: data.retro_error || t('profile.retro_hint'),
          text: user || t('profile.retro_add_user'),
          input: { current: user, note: t('profile.retro_user_note'), save: (value) => saveRetroAccount(value, key) }
        },
        {
          label: t('profile.retro_key'),
          hint: t('profile.retro_key_hint'),
          text: key ? t('profile.key_saved') : t('profile.key_none'),
          input: { secret: true, hasSaved: Boolean(key), current: '', note: t('profile.retro_key_note'), save: (value) => saveRetroAccount(user, value) }
        },
        ...(user || key
          ? [{ label: t('profile.retro_disconnect'), danger: true, run: () => saveRetroAccount('', '').then(refreshSettings) }]
          : [])
      ]
    }
  ];
}

async function saveRetroAccount(user: string, apiKey: string) {
  if (user && apiKey) showToast(t('profile.retro_checking'));
  const account = await invokeBackend('save_retro_account', { user, apiKey });
  state.retroAccount = account || { user, api_key: apiKey };
  if (user && apiKey) showToast(t('profile.retro_connected'), false, { kind: 'success' });
  else if (user || apiKey) showToast(user ? t('profile.retro_user_saved') : t('profile.retro_key_saved'));
  loadAchievements();
}

async function saveXboxAccount(apiKey: string) {
  if (apiKey) showToast(t('profile.xbox_checking'));
  const account = await invokeBackend('save_xbox_account', { apiKey });
  state.xboxAccount = account || { api_key: apiKey };
  showToast(apiKey ? t('profile.xbox_connected') : t('profile.xbox_disconnected'), false, { kind: 'success' });
  loadAchievements();
}

/** `null` : celui du lanceur Epic. Vide : aucun */
async function saveEpicAccount(accountId: string | null) {
  state.epicAccount = (await invokeBackend('save_epic_account', { accountId })) || state.epicAccount;
  showToast(state.epicAccount.off ? t('profile.epic_disconnected') : t('profile.epic_saved'), false, { kind: 'success' });
  loadAchievements();
}

async function changeEpicAccount(accountId: string | null) {
  try {
    await saveEpicAccount(accountId);
    refreshSettings();
  } catch (err) {
    showToast(String(err), true);
  }
}

// EA demande le mot de passe sur sa propre page, dans une fenêtre à part
async function signInToEa() {
  try {
    const account = await invokeBackend('ea_sign_in');
    if (!account) return; // fenêtre fermée avant la fin
    state.eaAccount = account;
    showToast(t('profile.ea_connected'), false, { kind: 'success' });
    refreshSettings();
    loadAchievements();
  } catch (err) {
    showToast(String(err), true);
  }
}

async function signOutOfEa() {
  try {
    await invokeBackend('ea_sign_out');
    state.eaAccount = { name: '', player: '', session: '' };
    showToast(t('profile.ea_disconnected'), false, { kind: 'success' });
    refreshSettings();
    loadAchievements();
  } catch (err) {
    showToast(String(err), true);
  }
}

// Tous les succès d'un jeu ; Retour ramène à l'écran d'où l'on vient
export async function openAchievements(progress: GameProgress) {
  const view: SettingsView = {
    mode: 'achievements',
    progress,
    list: null,
    category: 0,
    row: 0,
    zone: 'rows',
    picker: null,
    back: state.settings
  };
  state.settings = view;
  renderSettings();
  document.getElementById('settingsRows')!.scrollTop = 0;
  try {
    view.list = (await invokeBackend('game_achievements', { key: progress.key })) || [];
    syncProgressFromList(progress, view.list);
  } catch (err) {
    view.list = [];
    view.error = String(err);
  }
  if (state.settings === view) renderSettings();
}

function achievementRow(a: Achievement): SettingsRow {
  const intl = getIntlLocale();
  const secret = a.hidden && !a.unlocked;
  const rarity = a.rarity ? t('profile.ach_rarity', { pct: a.rarity.toLocaleString(intl, { maximumFractionDigits: 1 }) }) : '';
  return {
    label: secret ? t('profile.ach_hidden') : a.title,
    hint: [
      secret ? t('profile.ach_hidden_hint') : a.description,
      a.points && tCount(a.points, 'profile.points_one', 'profile.points_other')
    ]
      .filter(Boolean)
      .join(' · '),
    icon: a.icon || '',
    text: a.unlocked ? formatUnlockDate(a.unlocked_at) : rarity
  };
}

export function getAchievementCategories(): SettingsCategory[] {
  const { list, error } = state.settings;
  if (!list) return [{ label: t('hub.achievements'), note: t('profile.ach_loading'), rows: [] }];
  const part = (label: string, unlocked: boolean) => {
    const found = list.filter((a) => a.unlocked === unlocked);
    return { label: `${label} (${found.length})`, rows: found.map(achievementRow) };
  };
  const parts = [part(t('profile.ach_unlocked'), true), part(t('profile.ach_locked'), false)].filter((c) => c.rows.length);
  if (parts.length) return parts;
  return [emptyCategory({ label: t('hub.achievements') }, error || t('profile.ach_none'), { label: t('settings.back'), run: leaveSettings })];
}

export function gameTitleHtml(title: string, logo: string | null | undefined) {
  const text = escapeHtml(title);
  return logo ? `<h2><img src="${escapeHtml(logo)}" alt="${text}" /></h2>` : `<h2>${text}</h2>`;
}

/** L'image et le nom du joueur, ses jeux préférés dessous, sa bannière derrière */
export function profileHeadHtml() {
  const { name, color } = state.profile;
  const bg = safeColor(color);
  return `
    ${bannerHtml()}
    <div class="profile-id">
      <span class="settings-avatar" style="background:${bg};color:${inkOn(bg)}">${avatarHtml()}</span>
      <h2>${escapeHtml(name)}</h2>
    </div>
    ${showcaseHtml()}
  `;
}

export function progressHtml({ unlocked, total, text, percent }: ProgressLike) {
  const share = total > 0 ? Math.min(100, (unlocked * 100) / total) : percent != null ? Math.min(100, Math.max(0, percent)) : 0;
  const fallback = total > 0 ? `${unlocked} / ${total}` : percent != null ? `${unlocked} · ${percent}\u00a0%` : `${unlocked}`;
  return `<span class="set-progress"><span class="set-bar"><span style="width:${share}%"></span></span><span class="set-count">${escapeHtml(text || fallback)}</span></span>`;
}
