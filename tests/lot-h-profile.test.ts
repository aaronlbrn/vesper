// Lot H : profil (résumé, mur vide, bannière, jeux préférés, 12 couleurs), Bilan, visite guidée et Stockage
import assert from 'node:assert/strict';
import { after, beforeEach, test } from 'node:test';
import type { Game } from '../src/js/types.js';
import { calls, replies, settle, state, tap } from './helpers.js';

const $ = (id: string) => document.getElementById(id)!;
const pad = async (...actions: string[]) => {
  for (const action of actions) tap(action);
  await settle();
};

const { PROFILE_COLORS, inkOn } = await import('../src/js/constants.js');
const { openSettings, closeSettings, showSettingsCategory, activateSettingsRow } = await import('../src/js/settings.js');
const { achievementsOfGame, getProfileSettings, isPlatinumProgress, openAchievements, profileHeadHtml, progressHtml } = await import('../src/js/profile.js');
const { finishedGames } = await import('../src/js/profile-home.js');
const { finishedForGalaxy } = await import('../src/js/planets.js');
const { applyPlayers, openWho, closeWho } = await import('../src/js/players.js');
const { SHARP_WIDTH, openYear, closeYear } = await import('../src/js/year.js');
const { startTour, closeTour, tourAction } = await import('../src/js/tour.js');
const { showScreen } = await import('../src/js/home.js');

const baseGames = (): Game[] => [
  { id: 'steam:1', store_id: 'steam', store_name: 'Steam', title: 'Elden Ring', cover_data_url: 'data:image/png;base64,AA', hero_data_url: 'data:image/png;base64,BB', hidden: false },
  { id: 'steam:2', store_id: 'steam', store_name: 'Steam', title: 'Hades II', cover_data_url: 'data:image/png;base64,CC', hero_data_url: 'data:image/png;base64,DD', hidden: false },
  { id: 'gog:3', store_id: 'gog', store_name: 'GOG', title: 'Cyberpunk 2077', cover_data_url: 'data:image/png;base64,EE', hero_data_url: 'data:image/png;base64,FF', hidden: false },
  { id: 'epic:4', store_id: 'epic', store_name: 'Epic', title: 'Alan Wake 2', cover_data_url: 'data:image/png;base64,GG', hero_data_url: 'data:image/png;base64,HH', hidden: false }
];

beforeEach(() => {
  calls.length = 0;
  closeSettings();
  closeYear();
  closeWho();
  closeTour(false);
  state.games = baseGames();
  state.gameMeta = {};
  state.achievements = { games: [], recent: [] } as never;
  state.play = { sessions: [], shops: {}, playnite: [] };
  state.layout = { rows: [], favorites_sort: '', orders: {}, hidden_media: [], hidden_dock: [], hidden_rows: [], banner: '', banner_picture: '', banner_position: '', showcase: [] };
  state.profile = { id: 'owner', name: 'Aaron', color: PROFILE_COLORS[0].value, avatar: null, theme: null, look: null };
  state.players = [{ ...state.profile }];
  showScreen('home', { fresh: true });
});

after(() => setTimeout(() => process.exit(), 50));

// 1. Mur des jeux finis vide + autres écrans vides du profil

test('Mur des jeux finis vide : le bouton choisit un jeu, le marque Terminé et le montre sur le mur', async () => {
  openSettings('profile');
  await settle();

  // Aller sur Mur des jeux finis (catégorie 1)
  showSettingsCategory(1, 'rows');
  assert.ok($('settingsRows').textContent!.includes('Choisir un jeu terminé'));

  // ✕ ouvre la grille des jeux du joueur
  await pad('confirm');
  assert.equal(state.settings.pick?.kind, 'finished');
  assert.equal(document.querySelectorAll('#settingsRows .game-tile').length, 4);

  // Choisir le premier jeu, sans écrire de date -> marqué Terminé et affiché sur le mur
  await pad('confirm');
  await pad('menu');
  assert.equal(state.settings.pick, undefined);
  assert.equal(state.gameMeta['steam:1']?.status, 'completed');
  assert.ok(document.querySelector('#settingsRows .profile-wall'));
  assert.ok($('settingsRows').textContent!.includes('Elden Ring'));
  closeSettings();
});

test('Tous les écrans vides du profil répondent à ✕', async () => {
  const categories = getProfileSettings();
  for (const id of ['wall', 'recent', 'achievements', 'playtime']) {
    const cat = categories.find((c) => c.id === id);
    assert.ok(cat, `catégorie ${id} présente`);
    assert.equal(cat.rows.length, 1, `catégorie vide ${id} a une action`);
    assert.equal(typeof cat.rows[0].run, 'function', `action ✕ active sur ${id}`);
  }
});

// 2. Bannière et 3 jeux préférés : choix, aperçu, retrait, saveLayout, jeu désinstallé, état vide propre

test('Bannière et 3 jeux préférés : configurables à la manette, enregistrés par save_layout, et propres si vides ou désinstallés', async () => {
  // Rien choisi : aucune bannière ni case vide de jeux préférés
  openSettings('profile');
  await settle();
  assert.equal($('settingsHead').querySelector('.profile-banner'), null);
  assert.equal($('settingsHead').querySelector('.profile-showcase'), null);
  assert.ok($('settingsRows').textContent!.includes('Personnaliser'));

  // Ouvrir Personnaliser -> Bannière
  const customIdx = getProfileSettings().findIndex((c) => c.id === 'identity');
  showSettingsCategory(customIdx, 'rows');
  await activateSettingsRow(0);
  assert.equal(state.settings.pick?.kind, 'banner');
  assert.ok($('settingsHead').querySelector('.profile-banner'), 'conteneur d’aperçu présent');

  // Aller sur le 1er jeu (après « Aucune bannière » et « Importer ») et confirmer
  await pad('right', 'right', 'confirm');
  assert.equal(state.layout.banner, 'steam:1');
  assert.ok(calls.some((c) => c.cmd === 'save_layout' && c.args.layout.banner === 'steam:1'));
  assert.ok($('settingsHead').querySelector('.profile-banner img'));

  // Retirer la bannière (« Aucune bannière » à l'index 0)
  await activateSettingsRow(0);
  await pad('left', 'left', 'confirm');
  assert.equal(state.layout.banner, '');
  assert.equal($('settingsHead').querySelector('.profile-banner'), null);

  // Choisir 3 jeux préférés + refus du 4e + retrait en re-sélectionnant
  await activateSettingsRow(1);
  assert.equal(state.settings.pick?.kind, 'showcase');
  await pad('confirm', 'right', 'confirm', 'right', 'confirm');
  assert.deepEqual(state.layout.showcase, ['steam:1', 'steam:2', 'gog:3']);
  assert.equal($('settingsHead').querySelectorAll('.profile-showcase > span').length, 3);

  // 4e jeu refusé (max 3)
  await pad('right', 'confirm');
  assert.equal(state.layout.showcase!.length, 3);

  // Retirer le 3e en le sélectionnant à nouveau
  await pad('left', 'confirm');
  assert.deepEqual(state.layout.showcase, ['steam:1', 'steam:2']);
  assert.equal($('settingsHead').querySelectorAll('.profile-showcase > span').length, 2);

  // Jeu désinstallé : disparaît proprement de la bannière et de la vitrine
  state.layout.banner = 'steam:1';
  state.games = state.games.filter((g) => g.id !== 'steam:1');
  const html = profileHeadHtml();
  assert.ok(!html.includes('profile-banner'));
  assert.equal((html.match(/title="Hades II"/g) || []).length, 1);
  assert.ok(!html.includes('Elden Ring'));
  closeSettings();
});

/** Un sélecteur Windows qui rend cette image, et de quoi dessiner dans une page simulée */
function pickable(width: number, height: number) {
  replies.pick_picture = () => new ArrayBuffer(8);
  globalThis.createImageBitmap = async () => ({ width, height }) as never;
  const canvas = window.HTMLCanvasElement.prototype;
  canvas.getContext = () => ({ drawImage() {} }) as never;
  canvas.toDataURL = function () {
    return `data:image/webp;base64,${this.width}x${this.height}`;
  };
}
const called = (cmd: string) => calls.filter((c) => c.cmd === cmd);
const identityRow = (id: string) => getProfileSettings().find((c) => c.id === 'identity')!.rows.find((r) => r.id === id);
const openBannerPick = async () => {
  openSettings('profile');
  await settle();
  showSettingsCategory(getProfileSettings().findIndex((c) => c.id === 'identity'), 'rows');
  await activateSettingsRow(0);
};
const bannerImg = () => $('settingsHead').querySelector<HTMLImageElement>('.profile-banner img.on');

test('Bannière : sa propre image, gardée quand on montre un jeu, entière et jamais floutée', async () => {
  pickable(3000, 4000);
  replies.save_banner_picture = 'abc1';
  await openBannerPick();
  await pad('right', 'confirm');
  assert.deepEqual(called('save_banner_picture')[0].args.picture, { poster: '400x600', wide: '1920x2560' });
  assert.equal(state.settings.pick, undefined, 'retour à Personnaliser');
  assert.deepEqual([state.layout.banner, state.layout.banner_picture], ['own', 'abc1']);
  assert.equal(called('save_layout').at(-1)!.args.layout.banner_picture, 'abc1');
  assert.match(bannerImg()!.src, /mine\/abc1-wide/);
  assert.equal(identityRow('banner')!.text, 'Votre image');

  // Petite, elle reste nette : c'est elle qu'on a choisie
  Object.defineProperty(bannerImg()!, 'naturalWidth', { configurable: true, value: 640 });
  bannerImg()!.dispatchEvent(new window.Event('load'));
  assert.equal(bannerImg()!.classList.contains('is-soft'), false);

  // On rouvre sur elle ; un jeu la remplace sans la perdre
  await activateSettingsRow(0);
  assert.equal(state.settings.row, 2);
  assert.equal(document.querySelectorAll('#settingsRows .game-tile').length, 7);
  await pad('right', 'confirm');
  assert.deepEqual([state.layout.banner, state.layout.banner_picture], ['steam:1', 'abc1']);
  await activateSettingsRow(0);
  assert.equal(state.settings.row, 3);
  await pad('left', 'confirm');
  assert.equal(state.layout.banner, 'own');
  closeSettings();
});

test('Bannière : renoncer ou une image illisible ne change rien, et une seule fenêtre de Windows à la fois', async () => {
  state.layout.banner = 'steam:2';
  await openBannerPick();
  let give = (_: ArrayBuffer) => {};
  replies.pick_picture = () => new Promise((ok) => (give = ok));
  state.settings.row = 1;
  await pad('confirm', 'confirm');
  assert.equal(called('pick_picture').length, 1);
  give(new ArrayBuffer(0));
  await settle();
  assert.equal(state.settings.pick?.kind, 'banner', 'on choisit encore');

  replies.pick_picture = () => new ArrayBuffer(8);
  globalThis.createImageBitmap = () => Promise.reject(new Error('format'));
  await pad('confirm');
  assert.equal(called('pick_picture').length, 2);
  assert.equal(called('save_banner_picture').length, 0);
  assert.deepEqual([state.layout.banner, state.layout.banner_picture], ['steam:2', '']);
  closeSettings();
});

test('Bannière : la position se voit avant d’être choisie, suit la forme de l’image et repart au centre avec une autre', async () => {
  openSettings('profile');
  await settle();
  assert.equal(identityRow('banner-position'), undefined, 'rien à placer sans bannière');
  closeSettings();

  state.layout.banner = 'steam:1';
  openSettings('profile');
  await settle();
  const shape = (width: number, height: number) => {
    const sizes = { naturalWidth: width, naturalHeight: height, clientWidth: 1920, clientHeight: 820 };
    for (const [name, value] of Object.entries(sizes)) Object.defineProperty(bannerImg()!, name, { configurable: true, value });
    bannerImg()!.dispatchEvent(new window.Event('load'));
  };
  const labels = () => identityRow('banner-position')!.options!.map((o) => o.label);
  shape(1920, 1080);
  assert.deepEqual(labels(), ['Haut', 'Centre', 'Bas']);
  shape(3840, 1240);
  assert.deepEqual(labels(), ['Gauche', 'Centre', 'Droite']);

  showSettingsCategory(getProfileSettings().findIndex((c) => c.id === 'identity'), 'rows');
  await activateSettingsRow(1);
  await pad('down');
  assert.ok(bannerImg()!.classList.contains('at-end'), 'aperçu en direct');
  await pad('cancel');
  assert.ok(!bannerImg()!.classList.contains('at-end'));
  assert.equal($('settingsHead').querySelector('.is-framing'), null);
  assert.equal(called('save_layout').length, 0);

  await activateSettingsRow(1);
  await pad('down', 'confirm');
  assert.equal(called('save_layout').at(-1)!.args.layout.banner_position, 'end');
  assert.ok(bannerImg()!.classList.contains('at-end'));

  // La même la garde, une autre repart du centre
  await activateSettingsRow(0);
  await pad('confirm');
  assert.equal(state.layout.banner_position, 'end');
  await activateSettingsRow(0);
  await pad('right', 'confirm');
  assert.deepEqual([state.layout.banner, state.layout.banner_position], ['steam:2', '']);
  closeSettings();
});

// 3. 12 couleurs de profil + contraste noir/blanc

test('12 couleurs de profil avec contraste d’initiale noir/blanc dans Profil, Qui joue et Bilan', async () => {
  assert.equal(PROFILE_COLORS.length, 12);
  assert.equal(new Set(PROFILE_COLORS.map((c) => c.value)).size, 12);

  // Couleurs sombres -> initiale blanche ; couleurs claires -> initiale noire
  assert.equal(inkOn('#4a63e0'), '#ffffff');
  assert.equal(inkOn('#d63645'), '#ffffff');
  assert.equal(inkOn('#f2c14e'), '#0b0d11');
  assert.equal(inkOn('#7db4ff'), '#0b0d11');

  // Qui joue ? applique le contraste par joueur
  applyPlayers({
    active_player: 'owner',
    players: [
      { id: 'owner', name: 'Aaron', color: '#4a63e0', avatar: null, theme: null, look: null },
      { id: 'p2', name: 'Léa', color: '#f2c14e', avatar: null, theme: null, look: null }
    ]
  } as never);
  assert.equal(document.documentElement.style.getPropertyValue('--profile-ink'), '#ffffff');

  openWho();
  const avatars = [...document.querySelectorAll<HTMLElement>('#whoScreen .who-card .settings-avatar')];
  assert.equal(avatars[0].style.color, 'rgb(255, 255, 255)');
  assert.equal(avatars[1].style.color, 'rgb(11, 13, 17)');
  closeWho();

  // Profil applique aussi la couleur d'initiale
  assert.ok(profileHeadHtml().includes('color:#ffffff'));
});

// 4. Le profil s'ouvre sur le résumé

test('Le profil s’ouvre sur le résumé avec semaine, succès et accès Bilan / Personnaliser', async () => {
  const now = Math.floor(Date.now() / 1000);
  state.play = { sessions: [{ game_id: 'steam:1', title: 'Elden Ring', start: now - 3600, seconds: 5400 }], shops: {}, playnite: [] };
  replies.achievements_overview = {
    games: [{ key: 'steam:1', library_id: 'steam:1', title: 'Elden Ring', source: 'Steam', unlocked: 12, total: 42 }],
    recent: [{ game_key: 'steam:1', game_title: 'Elden Ring', title: 'Premier boss', unlocked_at: now - 1000 }]
  };

  openSettings('profile');
  await settle();
  assert.equal(state.settings.category, 0);
  assert.ok(document.querySelector('#settingsRows .profile-overview'));
  assert.ok($('settingsRows').textContent!.includes('Ces 7 derniers jours'));
  assert.ok($('settingsRows').textContent!.includes('1 h 30'));
  assert.ok($('settingsRows').textContent!.includes('Premier boss'));
  assert.ok($('settingsRows').textContent!.includes('Personnaliser'));
  closeSettings();
  delete replies.achievements_overview;
});

// 5. Bilan : seuil 1280px (fond flouté + jaquette nette) et bouton fermer

test('Bilan : image sous 1 280 px floutée avec jaquette nette devant, et bouton fermer présent', async () => {
  assert.equal(SHARP_WIDTH, 1280);
  const now = Math.floor(Date.now() / 1000);
  state.play = {
    sessions: [
      { game_id: 'steam:1', title: 'Elden Ring', start: now - 7200, seconds: 314 * 3600 },
      { game_id: 'steam:2', title: 'Hades II', start: now - 3600, seconds: 20 * 3600 }
    ],
    shops: {},
    playnite: []
  };
  openYear(new Date().getFullYear());
  const el = $('yearReview');
  const back = el.querySelector<HTMLImageElement>('.year-back');
  assert.ok(back);
  assert.ok(el.querySelector('.year-front'), 'jaquette nette préparée devant');
  assert.ok(el.querySelector('#btnYearClose'), 'bouton fermer présent');

  // Image basse def (< 1280px) -> is-soft activé
  Object.defineProperty(back, 'naturalWidth', { configurable: true, value: 640 });
  back.onload!(new window.Event('load'));
  assert.equal(el.classList.contains('is-soft'), true);

  // Image HD (>= 1280px) -> is-soft retiré
  Object.defineProperty(back, 'naturalWidth', { configurable: true, value: 1920 });
  back.onload!(new window.Event('load'));
  assert.equal(el.classList.contains('is-soft'), false);
  closeYear();
});

// 6. Visite guidée : plus de capitales, un seul Suivant/Passer, étape Clips sans cadre

test('Visite guidée : sans capitales, un seul Suivant / Passer, pas de cadre sur l’étape Clips', () => {
  startTour();
  const overlay = $('tourOverlay');
  assert.ok(overlay.classList.contains('open'));
  assert.ok(!overlay.textContent!.includes('VISITE GUIDÉE'));
  assert.ok(overlay.textContent!.includes('Visite guidée'));
  assert.equal((overlay.textContent!.match(/Suivant/g) || []).length, 1);
  assert.equal((overlay.textContent!.match(/Passer/g) || []).length, 1);

  // Étape 4 (index 3) = Clips : target null -> aucun .tour-spotlight
  tourAction('confirm');
  tourAction('confirm');
  tourAction('confirm');
  assert.equal(state.tour.step, 3);
  assert.equal(overlay.querySelector('.tour-spotlight'), null);
  closeTour(false);
});

// 7. Stockage : anneau + liste sans légende en double, cartes disques et lien par couleur

test('Stockage : anneau + liste sans légende en double, disques affichés et part mise en avant', async () => {
  replies.storage_overview = {
    total_games_bytes: 120e9,
    drives: [
      { drive: 'C:\\', label: 'Système', total_bytes: 1000e9, free_bytes: 250e9, games_bytes: 80e9 },
      { drive: 'D:\\', label: 'Jeux', total_bytes: 2000e9, free_bytes: 1400e9, games_bytes: 40e9 }
    ],
    games: [
      { game_id: 'steam:1', title: 'Elden Ring', store_id: 'steam', store_name: 'Steam', install_dir: 'C:\\Games\\ER', drive: 'C:\\', bytes: 80e9 },
      { game_id: 'steam:2', title: 'Hades II', store_id: 'steam', store_name: 'Steam', install_dir: 'D:\\Games\\H2', drive: 'D:\\', bytes: 40e9 }
    ]
  };
  state.storage = null as never;
  openSettings('global', null, 'storage');
  await settle();

  assert.ok($('settingsRows').querySelector('svg.storage-donut'));
  assert.equal($('settingsRows').querySelector('.storage-legend'), null, 'pas de légende en double');
  assert.equal($('settingsRows').querySelectorAll('.storage-drive').length, 2, 'cartes disques dans la place gagnée');
  assert.ok($('settingsRows').textContent!.includes('Système (C:)'));
  assert.ok($('settingsRows').textContent!.includes('Jeux (D:)'));

  // La couleur du point de la 1re ligne correspond à la 1re part de l'anneau
  const firstSlice = $('settingsRows').querySelector('.storage-slice[data-storage-slice="0"]')!;
  const firstDot = $('settingsRows').querySelector('.storage-row[data-storage-idx="0"] .storage-dot')!;
  assert.ok(firstSlice.classList.contains('active'));
  assert.ok(firstDot.getAttribute('style')!.includes(firstSlice.getAttribute('stroke')!));

  // Descendre met en avant la 2e part
  await pad('down');
  assert.ok($('settingsRows').querySelector('.storage-slice[data-storage-slice="1"]')!.classList.contains('active'));
  closeSettings();
  delete replies.storage_overview;
});

// 8. Succès Xbox sans total connu (total: 0) et jeux présents sur plusieurs boutiques

test('Un jeu Xbox sans total connu (total: 0) n’est jamais platiné, affiche sa progression et se met à jour à l’ouverture', async () => {
  state.games = [
    { id: 'steam:433340', store_id: 'steam', store_name: 'Steam', title: 'Slime Rancher', cover_data_url: 'data:image/png;base64,AA', hero_data_url: 'data:image/png;base64,BB', hidden: false }
  ];
  const xboxProgress = {
    key: 'xbox:625948041',
    title: 'Slime Rancher',
    source: 'Xbox',
    unlocked: 28,
    total: 0,
    percent: 45,
    last_unlock: 1700000000,
    image: null,
    library_id: null
  };
  const steamProgress = {
    key: 'steam:433340',
    title: 'Slime Rancher',
    source: 'Steam',
    unlocked: 30,
    total: 57,
    percent: 52,
    last_unlock: 1700000100,
    image: null,
    library_id: 'steam:433340'
  };
  state.achievements = { games: [steamProgress, xboxProgress], recent: [] } as never;

  assert.equal(isPlatinumProgress(xboxProgress), false);
  assert.equal(finishedGames().length, 0);
  assert.equal(finishedForGalaxy().length, 0);
  assert.ok(progressHtml(xboxProgress).includes('28 · 45\u00a0%'));
  assert.ok(!progressHtml(xboxProgress).includes('/ 0'));

  // Le résumé du profil ne doit pas compter le jeu Xbox comme terminé à 100 %
  replies.achievements_overview = state.achievements;
  openSettings('profile');
  await settle();
  assert.ok(!$('settingsRows').textContent!.includes('terminé à 100'));

  // Ouvrir les succès Xbox met à jour le vrai total depuis la liste détaillée
  replies.game_achievements = [
    ...Array.from({ length: 28 }, (_, i) => ({ title: `U${i}`, description: '', icon: null, unlocked: true, unlocked_at: 1700000000, rarity: null, points: 15, hidden: false })),
    ...Array.from({ length: 29 }, (_, i) => ({ title: `L${i}`, description: '', icon: null, unlocked: false, unlocked_at: 0, rarity: null, points: 15, hidden: false }))
  ];
  await openAchievements(xboxProgress);
  assert.equal(xboxProgress.total, 57);
  assert.equal(xboxProgress.unlocked, 28);
  assert.equal(isPlatinumProgress(xboxProgress), false);
  closeSettings();
  delete replies.achievements_overview;
  delete replies.game_achievements;
});

test('Plusieurs instances d’un même jeu : le mur et les succès ne se mélangent pas entre boutiques', () => {
  state.games = [
    { id: 'steam:433340', store_id: 'steam', store_name: 'Steam', title: 'Slime Rancher', cover_data_url: '', hero_data_url: '', hidden: false },
    { id: 'xbox:MonomiPark.SlimeRancher', store_id: 'xbox', store_name: 'Xbox', title: 'Slime Rancher', cover_data_url: '', hero_data_url: '', hidden: false }
  ];
  state.gameMeta = {
    'steam:433340': { status: 'completed', completed_at: 1700000000 },
    'xbox:MonomiPark.SlimeRancher': { status: 'platinum', completed_at: 1700000500 }
  };
  // Même jeu installé sur deux boutiques -> une seule tuile sur le mur, gardant le platine
  const wall = finishedGames();
  assert.equal(wall.length, 1);
  assert.equal(wall[0].platinum, true);

  // Jeu désinstallé marqué terminé ne devient pas platine à cause d’un jeu Xbox sans total connu (total: 0)
  state.games = [];
  state.gameMeta = { 'steam:433340': { status: 'completed', title: 'Slime Rancher', completed_at: 1700000000 } };
  state.achievements = {
    games: [
      { key: 'xbox:625948041', title: 'Slime Rancher', source: 'Xbox', unlocked: 28, total: 0, percent: 45, last_unlock: 1700000000, image: null, library_id: null }
    ],
    recent: []
  } as never;
  const awayWall = finishedGames();
  assert.equal(awayWall.length, 1);
  assert.equal(awayWall[0].platinum, false);

  // Si deux entrées de succès partagent un library_id, achievementsOfGame préfère celle au total connu
  state.achievements = {
    games: [
      { key: 'xbox:1', title: 'Slime Rancher', source: 'Xbox', unlocked: 5, total: 0, percent: 10, last_unlock: 1700000100, image: null, library_id: 'xbox:sr' },
      { key: 'xbox:2', title: 'Slime Rancher', source: 'Xbox', unlocked: 28, total: 57, percent: 49, last_unlock: 1700000000, image: null, library_id: 'xbox:sr' }
    ],
    recent: []
  } as never;
  assert.equal(achievementsOfGame('xbox:sr')?.key, 'xbox:2');
});
