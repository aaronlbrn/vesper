/* Profil et succès */
import { invokeBackend } from './backend.js';
import { PROFILE_COLORS } from './constants.js';
import { showToast } from './feedback.js';
import { escapeHtml, formatPlayed, formatUnlockDate, plural, safeColor } from './format.js';
import { openGameHub, renderGameHub } from './game-hub.js';
import { getGameRating, renderStarsText } from './game-meta.js';
import { avatarChoices, avatarHtml, renderHeader } from './header.js';
import { renderDetailsPeek, renderHeroDetails } from './home.js';
import { getPlayTimeRows, playedSeconds, playedThisWeek } from './play-time.js';
import { getPlayerRows } from './players.js';
import { closeSettings, refreshSettings, renderSettings } from './settings.js';
import { hasTauri, saveProfile, state } from './state.js';
import { openYear } from './year.js';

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
      renderHeroDetails();
      renderDetailsPeek();
      if (state.gameHub.open) renderGameHub();
      if (state.settings.mode === 'profile') refreshSettings();
    }
  } catch (err) {
    if (state.settings.mode === 'profile') showToast(String(err), true);
  }
}

export function achievementsOfGame(gameId) {
  const list = (state.achievements && state.achievements.games) || [];
  return list.find((g) => g.library_id === gameId) || null;
}

function achievementGameRow(progress) {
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
  const items = [];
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
  items.sort(
    (a, b) =>
      Number(b.isPlatinum) - Number(a.isPlatinum) ||
      b.rating - a.rating ||
      b.completedAt - a.completedAt ||
      b.played - a.played ||
      a.game.title.localeCompare(b.game.title, 'fr')
  );

  let note = 'Marquez vos jeux comme « Terminé » ou « 100 % » depuis leur Fiche pour construire votre mur.';
  if (items.length) {
    const totalCount = items.length;
    const platCount = items.filter((e) => e.isPlatinum).length;
    const rated = items.filter((e) => e.rating > 0);
    const parts = [`${totalCount.toLocaleString('fr-FR')} jeu${totalCount > 1 ? 'x terminés' : ' terminé'}`];
    if (platCount) parts.push(`${platCount.toLocaleString('fr-FR')} à 100 %`);
    if (rated.length) {
      const avg = rated.reduce((sum, e) => sum + e.rating, 0) / rated.length;
      parts.push(`Note moyenne ${avg.toLocaleString('fr-FR', { minimumFractionDigits: 0, maximumFractionDigits: 1 })} ★`);
    }
    note = parts.join(' · ');
  }

  return {
    label: 'Mur des jeux finis',
    note,
    rows: items.map(({ game, isPlatinum, rating, played }) => {
      const badge = isPlatinum ? '100 %' : 'Terminé';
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

export function getProfileSettings() {
  const data = state.achievements;
  const games = data ? data.games : [];
  const loading = data ? '' : 'Recherche des succès…';
  const year = new Date().getFullYear();
  return [
    {
      label: `Bilan ${year}`,
      note: 'Votre année en quelques pages : jeux les plus joués, habitudes et succès.',
      rows: [{ id: 'year', label: `Voir mon bilan ${year}`, hint: 'Tout est calculé sur ce PC, rien n’est envoyé', run: () => openYear(year) }]
    },
    getCompletedWallCategory(),
    {
      label: 'Derniers succès',
      note: loading || (data.recent.length ? '' : 'Vos prochains succès apparaîtront ici.'),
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
      label: 'Succès par jeu',
      note: loading || (games.length ? '' : 'Aucun succès trouvé. Les comptes pris en charge sont dans Comptes.'),
      rows: games.map(achievementGameRow)
    },
    {
      label: 'Temps de jeu',
      note: getPlayTimeRows().length
        ? 'Jeux lancés depuis Vesper et totaux récupérés sur vos launchers (Steam, GOG Galaxy, Xbox, Playnite, émulateurs).'
        : 'Le temps passé dans les jeux lancés depuis Vesper ou vos launchers apparaîtra ici.',
      rows: getPlayTimeRows()
    },
    { label: 'Joueurs', note: 'Chacun a ses favoris, ses collections, son temps de jeu, son bilan et son thème.', rows: getPlayerRows() },
    { label: 'Comptes', rows: getAccountRows() },
    {
      label: 'Image et nom',
      note: 'Ce profil reste sur ce PC.',
      rows: [
        {
          id: 'avatar',
          label: 'Image de profil',
          hint: 'Un dessin ou la jaquette d’un de vos jeux',
          artwork: 'avatar',
          images: avatarChoices,
          choose: (image) => {
            state.profile.avatar = image.value;
            saveProfile();
            renderHeader();
            if (state.settings.mode) renderSettings();
          }
        },
        {
          label: 'Nom',
          text: state.profile.name,
          input: {
            current: state.profile.name,
            maxLength: 24,
            note: '24 caractères au plus.',
            save: (name) => {
              state.profile.name = name || 'Joueur';
              saveProfile();
            }
          }
        },
        {
          label: 'Couleur',
          hint: 'Derrière l’initiale de votre nom',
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

function getAccountRows() {
  const data = state.achievements || {};
  const { user, api_key: key } = state.retroAccount;
  const rows = [
    {
      label: 'RetroAchievements',
      hint: data.retro_error || 'Succès des jeux rétro joués dans un émulateur compatible',
      text: user || 'Ajouter un nom',
      input: {
        current: user,
        note: 'Votre nom sur retroachievements.org.',
        save: (value) => saveRetroAccount(value, key)
      }
    },
    {
      label: 'Clé RetroAchievements',
      hint: 'Sur retroachievements.org, dans les réglages du compte, partie Keys',
      text: key ? 'Enregistrée' : 'Aucune',
      input: {
        secret: true,
        hasSaved: Boolean(key),
        current: '',
        note: 'Clé « Web API ». Elle permet seulement de lire vos succès et reste chiffrée sur ce PC. Laissez vide pour l’effacer.',
        save: (value) => saveRetroAccount(user, value)
      }
    }
  ];
  if (user || key) {
    rows.push({ label: 'Déconnecter RetroAchievements', danger: true, run: () => saveRetroAccount('', '').then(refreshSettings) });
  }
  rows.push({
    label: 'Steam',
    hint: 'Lu directement dans les fichiers de Steam',
    text: data.steam_found ? 'Connecté' : 'Non trouvé'
  });
  rows.push({
    label: 'GOG Galaxy',
    hint: 'Lit directement la base locale de GOG Galaxy (GOG, Xbox, Epic, EA…)',
    text: data.galaxy_found ? 'Connecté' : 'Non trouvé'
  });
  const xboxKey = (state.xboxAccount && state.xboxAccount.api_key) || '';
  rows.push({
    label: 'Xbox (OpenXBL)',
    hint: data.xbox_error || 'Clé API gratuite sur xbl.io pour lire vos succès Xbox Live en direct',
    text: data.xbox_gamertag || (xboxKey ? 'Enregistrée' : 'Non connecté'),
    input: {
      secret: true,
      hasSaved: Boolean(xboxKey),
      current: '',
      note: 'Clé API générée sur xbl.io (Profil → API Key). Chiffrée sur ce PC. Laissez vide pour déconnecter.',
      save: (value) => saveXboxAccount(value)
    }
  });
  const epicId = (state.epicAccount && state.epicAccount.account_id) || '';
  rows.push({
    label: 'Epic Games',
    hint: data.epic_error || 'ID de compte Epic (profil public requis) pour vos jeux Epic installés',
    text: epicId ? `${epicId.slice(0, 8)}…` : 'Non connecté',
    input: {
      current: epicId,
      maxLength: 32,
      note: 'ID de compte à 32 caractères (epicgames.com/account/personal). Laissez vide pour déconnecter.',
      save: (value) => saveEpicAccount(value)
    }
  });
  if (state.playniteInstalled || data.playnite_found) {
    rows.push({
      label: 'Playnite Achievements',
      hint: 'Repris de l’extension Playnite Achievements, après son actualisation dans Playnite',
      text: data.playnite_found ? 'Connecté' : 'Extension non trouvée'
    });
  }
  return rows;
}

async function saveRetroAccount(user, apiKey) {
  if (user && apiKey) showToast('Vérification auprès de RetroAchievements…');
  const account = await invokeBackend('save_retro_account', { user, apiKey });
  state.retroAccount = account || { user, api_key: apiKey };
  if (user && apiKey) showToast('RetroAchievements est connecté.');
  else if (user || apiKey) showToast(user ? 'Nom enregistré. Ajoutez maintenant la clé.' : 'Clé enregistrée. Ajoutez maintenant le nom.');
  loadAchievements();
}

async function saveXboxAccount(apiKey) {
  if (apiKey) showToast('Vérification de la clé Xbox (OpenXBL)…');
  const account = await invokeBackend('save_xbox_account', { apiKey });
  state.xboxAccount = account || { api_key: apiKey };
  showToast(apiKey ? 'Compte Xbox connecté.' : 'Compte Xbox déconnecté.');
  loadAchievements();
}

async function saveEpicAccount(accountId) {
  const account = await invokeBackend('save_epic_account', { accountId });
  state.epicAccount = account || { account_id: accountId };
  showToast(accountId ? 'Compte Epic Games enregistré.' : 'Compte Epic Games déconnecté.');
  loadAchievements();
}

// Tous les succès d'un jeu ; Retour ramène à l'écran d'où l'on vient
export async function openAchievements(progress) {
  const view = {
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
  document.getElementById('settingsRows').scrollTop = 0;
  try {
    view.list = (await invokeBackend('game_achievements', { key: progress.key })) || [];
  } catch (err) {
    view.list = [];
    view.error = String(err);
  }
  if (state.settings === view) renderSettings();
}

function achievementRow(a) {
  const secret = a.hidden && !a.unlocked;
  const rarity = a.rarity ? `${a.rarity.toLocaleString('fr-FR', { maximumFractionDigits: 1 })} % des joueurs` : '';
  return {
    label: secret ? 'Succès caché' : a.title,
    hint: [secret ? 'Continuez à jouer pour le découvrir' : a.description, a.points && plural(a.points, 'point')]
      .filter(Boolean)
      .join(' · '),
    icon: a.icon || '',
    text: a.unlocked ? formatUnlockDate(a.unlocked_at) : rarity
  };
}

export function getAchievementCategories() {
  const { list, error } = state.settings;
  if (!list) return [{ label: 'Succès', note: 'Recherche des succès…', rows: [] }];
  const part = (label, unlocked) => {
    const found = list.filter((a) => a.unlocked === unlocked);
    return { label: `${label} (${found.length})`, rows: found.map(achievementRow) };
  };
  const parts = [part('Débloqués', true), part('À débloquer', false)].filter((c) => c.rows.length);
  return parts.length ? parts : [{ label: 'Succès', note: error || 'Aucun succès pour ce jeu.', rows: [] }];
}

export function gameTitleHtml(title, logo) {
  const text = escapeHtml(title);
  return logo ? `<h2><img src="${escapeHtml(logo)}" alt="${text}" /></h2>` : `<h2>${text}</h2>`;
}

export function profileHeadHtml() {
  const { name, color } = state.profile;
  const data = state.achievements;
  let lines = '';
  if (data) {
    const unlocked = data.games.reduce((sum, g) => sum + g.unlocked, 0);
    const complete = data.games.filter((g) => g.total && g.unlocked >= g.total).length;
    const played = data.games.filter((g) => g.unlocked).length;
    lines = `<p>${unlocked.toLocaleString('fr-FR')} succès dans ${played} jeu${played > 1 ? 'x' : ''}</p>`;
    if (complete) lines += `<p>${complete} jeu${complete > 1 ? 'x terminés' : ' terminé'} à 100 %</p>`;
    if (data.retro_user) lines += `<p>${plural(data.retro_points, 'point')} RetroAchievements</p>`;
    if (data.xbox_gamerscore) lines += `<p>${data.xbox_gamerscore.toLocaleString('fr-FR')} G (Xbox)</p>`;
  }
  const completedMeta = Object.values(state.gameMeta || {}).filter(
    (m) => m && (m.status === 'completed' || m.status === 'platinum')
  ).length;
  if (completedMeta > 0) {
    lines += `<p>${completedMeta.toLocaleString('fr-FR')} jeu${completedMeta > 1 ? 'x terminés' : ' terminé'}</p>`;
  }
  const week = playedThisWeek();
  if (week >= 60) lines += `<p>${formatPlayed(week)} de jeu ces 7 derniers jours</p>`;
  return `
    <span class="settings-avatar" style="background:${safeColor(color)}">${avatarHtml()}</span>
    <h2>${escapeHtml(name)}</h2>
    ${lines}
  `;
}

export function progressHtml({ unlocked, total, text }) {
  const share = total ? Math.min(100, (unlocked * 100) / total) : 0;
  return `<span class="set-progress"><span class="set-bar"><span style="width:${share}%"></span></span><span class="set-count">${escapeHtml(text || `${unlocked} / ${total}`)}</span></span>`;
}
