/* Profil et succès */
import { invokeBackend } from './backend.js';
import { PROFILE_COLORS } from './constants.js';
import { showToast } from './feedback.js';
import { escapeHtml, formatPlayed, formatUnlockDate, safeColor } from './format.js';
import { openGameHub, renderGameHub } from './game-hub.js';
import { getGameRating, renderStarsText } from './game-meta.js';
import { avatarChoices, avatarHtml, renderHeader } from './header.js';
import { refreshGameFacts } from './home.js';
import { getIntlLocale, t, tCount } from './i18n.js';
import { importAvatar } from './picture.js';
import { getPlayTimeRows, playedSeconds, playedThisWeek } from './play-time.js';
import { getPlayerRows } from './players.js';
import { closeSettings, refreshSettings, renderSettings } from './settings.js';
import { hasTauri, saveProfile, state } from './state.js';
import { openYear } from './year.js';
import type { ProgressLike, SettingsCategory, SettingsRow, QuickItem, SettingsView, Game } from './types.js';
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
    }
  } catch (err) {
    if (state.settings.mode === 'profile') showToast(String(err), true);
  }
}

/** Les trois succès les plus faciles qui restent à débloquer. Les secrets le restent */
export async function nextAchievements(key: string) {
  try {
    const list = await invokeBackend('game_achievements', { key });
    return (Array.isArray(list) ? list : [])
      .filter((a) => !a.unlocked && !a.hidden)
      .sort((a, b) => (b.rarity || 0) - (a.rarity || 0))
      .slice(0, 3);
  } catch (_) {
    return [];
  }
}

export function achievementsOfGame(gameId: string) {
  const list = (state.achievements && state.achievements.games) || [];
  return list.find((g) => g.library_id === gameId) || null;
}

function achievementGameRow(progress: GameProgress) {
  const game = state.games.find((g) => g.id === progress.library_id);
  return {
    label: progress.title,
    hint: progress.source,
    poster: (game && game.cover_data_url) || progress.image || '',
    progress,
    run: () => openAchievements(progress)
  };
}

function getCompletedWallCategory() {
  const items: { game: Game; isPlatinum: boolean; rating: number; completedAt: number; played: number }[] = [];
  for (const game of state.games || []) {
    const meta = (state.gameMeta && state.gameMeta[game.id]) || {};
    const ach = achievementsOfGame(game.id);
    const achComplete = Boolean(ach && ach.total > 0 && ach.unlocked >= ach.total);
    const isCompleted = meta.status === 'completed' || meta.status === 'platinum' || achComplete;
    if (!isCompleted) continue;
    const isPlatinum = meta.status === 'platinum' || achComplete;
    const rating = getGameRating(game.id);
    const completedAt = Number(meta.completed_at) || 0;
    const played = playedSeconds(game.id);
    items.push({ game, isPlatinum, rating, completedAt, played });
  }
  const intl = getIntlLocale();
  items.sort(
    (a, b) =>
      Number(b.isPlatinum) - Number(a.isPlatinum) ||
      b.rating - a.rating ||
      b.completedAt - a.completedAt ||
      b.played - a.played ||
      a.game.title.localeCompare(b.game.title, intl)
  );

  let note = t('profile.wall_empty');
  if (items.length) {
    const totalCount = items.length;
    const platCount = items.filter((e) => e.isPlatinum).length;
    const rated = items.filter((e) => e.rating > 0);
    const parts = [tCount(totalCount, 'profile.completed_one', 'profile.completed_other')];
    if (platCount) parts.push(t('profile.wall_platinum_count', { count: platCount.toLocaleString(intl) }));
    if (rated.length) {
      const avg = rated.reduce((sum, e) => sum + e.rating, 0) / rated.length;
      parts.push(t('profile.wall_avg_rating', { avg: avg.toLocaleString(intl, { minimumFractionDigits: 0, maximumFractionDigits: 1 }) }));
    }
    note = parts.join(' · ');
  }

  return {
    label: t('profile.completed_wall'),
    note,
    rows: items.map(({ game, isPlatinum, rating, played }) => {
      const badge = isPlatinum ? t('profile.badge_100') : t('profile.badge_completed');
      const stars = renderStarsText(rating);
      return {
        label: game.title,
        hint: [badge, stars, played >= 60 ? formatPlayed(played) : ''].filter(Boolean).join(' · '),
        poster: game.cover_data_url || '',
        text: rating > 0 ? '★'.repeat(rating) : badge,
        run: () => {
          closeSettings();
          openGameHub(game.id);
        }
      };
    })
  };
}

export function getProfileSettings(): SettingsCategory[] {
  const data = state.achievements;
  const games = data ? data.games : [];
  const loading = data ? '' : t('profile.ach_loading');
  const year = new Date().getFullYear();
  return [
    {
      label: t('profile.year_review', { year }),
      note: t('profile.year_note'),
      rows: [{ id: 'year', label: t('profile.year_open', { year }), hint: t('profile.year_open_hint'), run: () => openYear(year) }]
    },
    getCompletedWallCategory(),
    {
      label: t('profile.recent_achievements'),
      note: loading || (data!.recent.length ? '' : t('profile.recent_ach_empty')),
      rows: (data ? data.recent : []).map((a) => ({
        label: a.title,
        hint: [a.game_title, a.description].filter(Boolean).join(' · '),
        icon: a.icon || '',
        text: formatUnlockDate(a.unlocked_at),
        run: () => {
          const progress = games.find((g) => g.key === a.game_key);
          if (progress) openAchievements(progress);
        }
      }))
    },
    {
      label: t('profile.achievements_by_game'),
      note: loading || (games.length ? '' : t('profile.ach_by_game_empty')),
      rows: games.map(achievementGameRow)
    },
    {
      label: t('profile.playtime'),
      note: getPlayTimeRows().length
        ? t('profile.playtime_note')
        : t('profile.playtime_empty'),
      rows: getPlayTimeRows()
    },
    { label: t('profile.players'), note: t('profile.players_note'), rows: getPlayerRows() },
    { label: t('profile.accounts'), rows: getAccountRows() },
    {
      label: t('profile.identity'),
      note: t('profile.identity_note'),
      rows: [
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
          set: (value) => {
            state.profile.color = value;
          }
        }
      ]
    }
  ];
}

function getAccountRows(): SettingsRow[] {
  const data = state.achievements || ({} as Partial<Overview>);
  const { user, api_key: key } = state.retroAccount;
  const rows: SettingsRow[] = [
    {
      label: 'RetroAchievements',
      hint: data.retro_error || t('profile.retro_hint'),
      text: user || t('profile.retro_add_user'),
      input: {
        current: user,
        note: t('profile.retro_user_note'),
        save: (value) => saveRetroAccount(value, key)
      }
    },
    {
      label: t('profile.retro_key'),
      hint: t('profile.retro_key_hint'),
      text: key ? t('profile.key_saved') : t('profile.key_none'),
      input: {
        secret: true,
        hasSaved: Boolean(key),
        current: '',
        note: t('profile.retro_key_note'),
        save: (value) => saveRetroAccount(user, value)
      }
    }
  ];
  if (user || key) {
    rows.push({ label: t('profile.retro_disconnect'), danger: true, run: () => saveRetroAccount('', '').then(refreshSettings) });
  }
  rows.push({
    label: 'Steam',
    hint: t('profile.steam_hint'),
    text: data.steam_found ? t('profile.connected') : t('profile.not_found')
  });
  rows.push({
    label: 'GOG Galaxy',
    hint: t('profile.galaxy_hint'),
    text: data.galaxy_found ? t('profile.connected') : t('profile.not_found')
  });
  const xboxKey = (state.xboxAccount && state.xboxAccount.api_key) || '';
  rows.push({
    label: 'Xbox (OpenXBL)',
    hint: data.xbox_error || t('profile.xbox_hint'),
    text: data.xbox_gamertag || (xboxKey ? t('profile.key_saved') : t('profile.not_connected')),
    input: {
      secret: true,
      hasSaved: Boolean(xboxKey),
      current: '',
      note: t('profile.xbox_key_note'),
      save: (value) => saveXboxAccount(value)
    }
  });
  const epicId = (state.epicAccount && state.epicAccount.account_id) || '';
  rows.push({
    label: 'Epic Games',
    hint: data.epic_error || t('profile.epic_hint'),
    text: epicId ? `${epicId.slice(0, 8)}…` : t('profile.not_connected'),
    input: {
      current: epicId,
      maxLength: 32,
      note: t('profile.epic_note'),
      save: (value) => saveEpicAccount(value)
    }
  });
  if (state.playniteInstalled || data.playnite_found) {
    rows.push({
      label: 'Playnite Achievements',
      hint: t('profile.playnite_hint'),
      text: data.playnite_found ? t('profile.connected') : t('profile.playnite_not_found')
    });
  }
  return rows;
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

async function saveEpicAccount(accountId: string) {
  const account = await invokeBackend('save_epic_account', { accountId });
  state.epicAccount = account || { account_id: accountId };
  showToast(accountId ? t('profile.epic_saved') : t('profile.epic_disconnected'), false, { kind: 'success' });
  loadAchievements();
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
  } catch (err) {
    view.list = [];
    view.error = String(err);
  }
  if (state.settings === view) renderSettings();
}

function achievementRow(a: Achievement) {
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
  return parts.length ? parts : [{ label: t('hub.achievements'), note: error || t('profile.ach_none'), rows: [] }];
}

export function gameTitleHtml(title: string, logo: string | null | undefined) {
  const text = escapeHtml(title);
  return logo ? `<h2><img src="${escapeHtml(logo)}" alt="${text}" /></h2>` : `<h2>${text}</h2>`;
}

export function profileHeadHtml() {
  const intl = getIntlLocale();
  const { name, color } = state.profile;
  const data = state.achievements;
  let lines = '';
  if (data) {
    const unlocked = data.games.reduce((sum, g) => sum + g.unlocked, 0);
    const complete = data.games.filter((g) => g.total && g.unlocked >= g.total).length;
    const played = data.games.filter((g) => g.unlocked).length;
    lines = `<p>${escapeHtml(tCount(played, 'profile.head_ach_one', 'profile.head_ach_other', { unlocked: unlocked.toLocaleString(intl), games: played }))}</p>`;
    if (complete) lines += `<p>${escapeHtml(tCount(complete, 'profile.head_complete_one', 'profile.head_complete_other'))}</p>`;
    if (data.retro_user) {
      lines += `<p>${escapeHtml(tCount(data.retro_points, 'profile.head_retro_one', 'profile.head_retro_other'))}</p>`;
    }
    if (data.xbox_gamerscore) lines += `<p>${data.xbox_gamerscore.toLocaleString(intl)} G (Xbox)</p>`;
  }
  const completedMeta = Object.values(state.gameMeta || {}).filter(
    (m) => m && (m.status === 'completed' || m.status === 'platinum')
  ).length;
  if (completedMeta > 0) {
    lines += `<p>${escapeHtml(tCount(completedMeta, 'profile.completed_one', 'profile.completed_other'))}</p>`;
  }
  const week = playedThisWeek();
  if (week >= 60) lines += `<p>${escapeHtml(t('profile.head_week', { time: formatPlayed(week) }))}</p>`;
  return `
    <span class="settings-avatar" style="background:${safeColor(color)}">${avatarHtml()}</span>
    <h2>${escapeHtml(name)}</h2>
    ${lines}
  `;
}

export function progressHtml({ unlocked, total, text }: ProgressLike) {
  const share = total ? Math.min(100, (unlocked * 100) / total) : 0;
  return `<span class="set-progress"><span class="set-bar"><span style="width:${share}%"></span></span><span class="set-count">${escapeHtml(text || `${unlocked} / ${total}`)}</span></span>`;
}
