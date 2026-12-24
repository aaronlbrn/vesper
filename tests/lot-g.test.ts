import { after, test } from 'node:test';
import assert from 'node:assert/strict';
import type { Clip } from '../src/js/backend-types.js';
import { emit, errors, settle, state } from './helpers.js';

after(() => setTimeout(() => process.exit(), 50));

const $ = (id: string) => window.document.getElementById(id)!;
const { openGameHub, closeGameHub } = await import('../src/js/game-hub.js');
const { launchGame, closeLaunchScreen, leaveLaunch } = await import('../src/js/launch.js');
const { updateClock } = await import('../src/js/feedback.js');
const { showScreen } = await import('../src/js/home.js');
const { closeSessionEnd } = await import('../src/js/session-end.js');
const { prefs } = await import('../src/js/prefs.js');

const now = () => Math.floor(Date.now() / 1000);

test('Fiche : jeu jamais lancé propose une invitation claire, sans zéro ni section vide', async () => {
  const unplayed = state.games[1]; // steam:2, last_played_unix: 0
  const savedStore = unplayed.store_name;
  const savedDetails = unplayed.details;
  state.play = { sessions: [], shops: {}, playnite: [] };
  state.gameMeta = { [unplayed.id]: { times: { main: 40 * 3600 } } as never };
  unplayed.store_name = '';
  unplayed.details = {};
  try {
    openGameHub(unplayed.id);
    const hub = $('gameHub');
    const invite = hub.querySelector('.hub-first-play');
    assert.ok(invite, 'carte invitation à jouer présente');
    assert.match(invite.textContent!, /Jamais joué/);
    assert.match(invite.textContent!, /Votre première partie vous attend/);
    assert.match(invite.textContent!, /40 h/);
    assert.doesNotMatch(hub.textContent!, /\b0\s*(min|h)\b/, 'pas de zéros');
    assert.equal(hub.querySelector('.hub-about'), null, 'pas de section À propos vide');
  } finally {
    closeGameHub({ covered: true });
    unplayed.store_name = savedStore;
    unplayed.details = savedDetails;
    state.gameMeta = {};
  }
});

test('Fiche : sans succès, page complète (temps multi-boutiques, 7j, durées, clips, note, infos, collections)', async () => {
  const game = state.games[0]; // steam:1
  const savedDetails = game.details;
  const savedCollections = state.collections;
  const t0 = now();
  game.details = {
    developer: 'Studio Nord',
    publisher: 'Éditeur Sud',
    year: 2024,
    genres: ['Action', 'RPG'],
    description: 'Une aventure complète.',
    controller_support: 'full',
    local_coop: true,
    online_interactions: true,
    in_game_purchases: true,
    metacritic: 88,
    steam_review_score: 94,
    steam_review_desc: 'Extrêmement positif'
  };
  state.play = {
    sessions: [
      { game_id: game.id, title: game.title, start: t0 - 3600 * 2, seconds: 5400 },
      { game_id: game.id, title: game.title, start: t0 - 86400 * 2, seconds: 3600 }
    ],
    shops: { [game.id]: { steam: 18 * 3600, xbox: 10 * 3600 } },
    playnite: []
  };
  state.gameMeta = {
    [game.id]: {
      note: 'Finir la quête de la tour',
      rating: 4,
      times: { main: 30 * 3600, extra: 50 * 3600, full: 90 * 3600 }
    } as never
  };
  state.collections = [{ id: 'col1', name: 'Incontournables', game_ids: [game.id] }];
  state.clips = [
    { id: 'clip-a', game: game.title, kind: 'video', thumb: 'http://asset.localhost/t1.jpg', duration_ms: 18000, created: t0 - 600 } as Clip
  ];
  state.achievements = { games: [], recent: [] } as never;
  try {
    openGameHub(game.id);
    const hub = $('gameHub');
    const text = hub.textContent!;
    assert.match(text, /28 h/, 'temps total additionné (Steam + Xbox)');
    assert.match(text, /Steam 18 h · Xbox 10 h/, 'détail par boutique');
    assert.match(text, /7 derniers jours/, 'carte 7 derniers jours');
    assert.equal(hub.querySelectorAll('.hub-days > span').length, 7, 'sept barres journalières');
    assert.match(text, /Dernier clip/, 'carte dernier clip');
    assert.match(text, /30 h.*50 h.*90 h/s, 'durées estimées complètes');
    assert.match(text, /Finir la quête de la tour/, 'pense-bête');
    assert.match(hub.querySelector('.hub-stars.is-stars')?.textContent || '', /★★★★☆/, 'note du joueur');
    // Section À propos : tout ce que l'accueil abrège
    const about = hub.querySelector('.hub-about')!.textContent!;
    for (const expected of [
      'Studio Nord',
      'Éditeur Sud',
      'Manette complète',
      'Coop locale',
      'Interactions en ligne',
      'Achats intégrés',
      'Metacritic 88',
      'Incontournables'
    ]) {
      assert.ok(about.includes(expected), `info présente dans À propos : ${expected}`);
    }
    assert.match(hub.querySelector('.hub-meta-line')!.textContent!, /2024/, 'année présente');
  } finally {
    closeGameHub({ covered: true });
    game.details = savedDetails;
    state.collections = savedCollections;
    state.clips = [];
    state.gameMeta = {};
    state.achievements = null;
    state.play = { sessions: [], shops: {}, playnite: [] };
  }
});

test('Fiche : l’heure en haut à droite suit celle de l’accueil et se met à jour', () => {
  $('clock').textContent = '21:42';
  openGameHub(state.games[0].id);
  try {
    const hubClock = $('gameHub').querySelector('.hub-clock.clock.mono');
    assert.ok(hubClock, 'horloge présente dans la Fiche');
    assert.equal(hubClock.textContent, '21:42');
    updateClock();
    assert.equal(hubClock.textContent, $('clock').textContent, 'mise à jour synchronisée');
  } finally {
    closeGameHub({ covered: true });
  }
});

test('Écran de lancement : passage de « Démarrage… » à « Le jeu n’a pas démarré » sans reconstruire le logo', async () => {
  const game = state.games[0];
  const savedLogo = game.logo_data_url;
  game.logo_data_url = 'http://asset.localhost/logo.png';
  state.tvStatus = { tv_mode_active: true, stream_mode_active: false, pending_crash_recovery: false, active_game_title: null, last_actions: [] };
  try {
    await launchGame(game);
    const screen = $('launchScreen');
    const logoBefore = screen.querySelector('.launch-logo');
    assert.ok(logoBefore, 'logo présent');
    assert.match(screen.querySelector('.launch-state')!.textContent!, /Démarrage/);
    assert.ok(screen.querySelector('.launch-pulse'), 'barre de progression présente');

    emit('vesper://launch', { game_id: game.id, state: 'failed', message: 'La boutique ne répond pas.' });
    await settle();
    assert.equal(screen.querySelector('.launch-logo'), logoBefore, 'même nœud logo : aucun saut');
    assert.match(screen.querySelector('.launch-state')!.textContent!, /n’a pas démarré/);
    assert.equal(screen.querySelector('.launch-pulse'), null, 'barre retirée en échec');
    assert.match(screen.querySelector('.launch-message')!.textContent!, /La boutique ne répond pas/);
  } finally {
    closeLaunchScreen();
    game.logo_data_url = savedLogo;
    state.tvStatus = { tv_mode_active: false, stream_mode_active: false, pending_crash_recovery: false, active_game_title: null, last_actions: [] };
  }
});

test('Carte « Partie terminée » : retire details-enter, pose session-open puis le retire proprement', async () => {
  showScreen('home', { fresh: true });
  $('heroDetails').classList.add('details-enter');
  emit('vesper://session-ended', {
    game_id: state.games[0].id,
    title: state.games[0].title,
    start_unix: now() - 4000,
    seconds: 4000
  });
  await settle();
  try {
    assert.equal($('sessionCard').classList.contains('open'), true);
    assert.equal(document.body.classList.contains('session-open'), true, 'colonne de droite effacée');
    assert.equal($('heroDetails').classList.contains('details-enter'), false, 'details-enter retiré pour ne pas bloquer le fondu');
  } finally {
    closeSessionEnd();
  }
  assert.equal($('sessionCard').classList.contains('open'), false);
  assert.equal(document.body.classList.contains('session-open'), false, 'colonne de droite rendue');
});

test('Transitions jaquette -> Fiche -> lancement : utilisent transform/opacity et se nettoient sans fuite', async () => {
  const proto = window.Element.prototype;
  const { animate, getBoundingClientRect } = proto;
  const log: [string, string[]][] = [];
  proto.animate = function (this: Element, frames: Keyframe[] | PropertyIndexedKeyframes | null) {
    const first = Array.isArray(frames) ? frames[0] : frames;
    log.push([this.id || this.className, Object.keys(first || {})]);
    return { cancel() {}, reverse() {}, finished: Promise.resolve() } as never;
  } as never;
  proto.getBoundingClientRect = function (this: Element) {
    return (
      this.matches('.poster')
        ? { left: 80, top: 160, width: 220, height: 320 }
        : { left: 60, top: 200, width: 300, height: 120, right: 360, bottom: 320 }
    ) as DOMRect;
  };
  state.tvStatus = { tv_mode_active: true, stream_mode_active: false, pending_crash_recovery: false, active_game_title: null, last_actions: [] };
  showScreen('home', { fresh: true });
  try {
    openGameHub(state.games[0].id);
    assert.equal(state.gameHub.open, true);
    assert.equal(log.some(([who]) => who === 'poster-flight'), false, 'la Fiche s’ouvre en fondu sans zoom sur la jaquette');
    assert.equal(document.querySelector('.poster-flight'), null, 'aucune jaquette volante sur la Fiche');

    // Fiche -> Lancement : ferme la Fiche une fois couverte
    await launchGame(state.games[0]);
    await settle();
    assert.equal($('launchScreen').classList.contains('open'), true);
    assert.equal(state.gameHub.open, false, 'la Fiche s’est refermée derrière le lancement');

    // Accueil -> Lancement : on entre dans l'image (styles.css), aucune jaquette ne vole
    closeLaunchScreen();
    log.length = 0;
    await launchGame(state.games[0]);
    assert.equal($('launchScreen').classList.contains('open'), true);
    assert.equal(log.some(([who]) => who === 'poster-flight'), false, 'pas de vol depuis la jaquette');
    assert.ok(log.every(([, keys]) => !keys.includes('clipPath')), 'jamais clipPath : seulement transform et opacity');
    await settle();

    // On renonce : l'écran redevient la jaquette, nettoyée sans fuite
    log.length = 0;
    leaveLaunch();
    assert.equal($('launchScreen').classList.contains('open'), false);
    assert.ok(log.some(([who, keys]) => who === 'poster-flight' && keys.includes('transform')), 'la jaquette reprend sa place');
    assert.ok(log.every(([, keys]) => !keys.includes('clipPath')));
    await settle();
    assert.equal(document.querySelector('.poster-flight'), null, 'jaquette volante nettoyée');
    assert.equal($('launchScreen').classList.contains('from-poster'), false);

    // Mode animations réduites : aucun vol
    prefs.motion = 'reduced';
    await launchGame(state.games[0]);
    log.length = 0;
    leaveLaunch();
    assert.equal(log.some(([who]) => who === 'poster-flight'), false, 'reduced-motion respecté');
  } finally {
    prefs.motion = 'auto';
    closeLaunchScreen();
    closeGameHub({ covered: true });
    Object.assign(proto, { animate, getBoundingClientRect });
    state.tvStatus = { tv_mode_active: false, stream_mode_active: false, pending_crash_recovery: false, active_game_title: null, last_actions: [] };
    showScreen('home', { fresh: true });
  }
});

test('aucune erreur frontend pendant les tests du Lot G', () => {
  assert.deepEqual(errors, []);
});
