// Audit n° 8, le feeling : chaque geste répond, la Fiche ne se coupe ni ne clignote, plus rien ne saute, badges discrets
import assert from 'node:assert/strict';
import { after, beforeEach, test } from 'node:test';
import { readdirSync, readFileSync } from 'node:fs';
import { calls, dispatchControllerAction, emit, errors, replies, settle, state, tap, type Loose } from './helpers.js';
import { css } from './css.js';

const js = (name: string) => import(`../src/js/${name}.js`);
const { renderStage, showScreen } = await js('home');
const { showNotification } = await js('feedback');
const { closeGameHub, openGameHub } = await js('game-hub');
const { closeLaunchScreen } = await js('launch');
const { closeSessionEnd } = await js('session-end');
const { closeSettings, openSettings } = await js('settings');
const { closeQuickMenu } = await js('quick-menu');
const { finishArrange, startArrange } = await js('arrange');
const { setPref } = await js('prefs');
const { setLocale, t } = await js('i18n');
const { formatAbout } = await js('format');

const $ = (sel: string) => document.querySelector<HTMLElement>(sel);
const text = (sel: string) => $(sel)?.textContent?.replace(/\s+/g, ' ').trim() ?? '';
const proto = window.Element.prototype;
const TV = { tv_mode_active: true, stream_mode_active: false, pending_crash_recovery: false, active_game_title: null, last_actions: [] };

let played: string[] = [];
const haptics = () => calls.filter((c) => c.cmd === 'pad_haptic').map((c) => c.args.kind);
const launches = () => calls.filter((c) => c.cmd === 'launch_installed_game').length;
/** Ce qu'on entend pendant ces gestes, et rien d'avant */
const heard = async (...actions: string[]) => {
  played = [];
  calls.length = 0;
  for (const action of actions) tap(action);
  await settle();
  return played;
};

/** Ce qui bouge : chaque appel à animate(), avec l'élément */
type Move = { el: HTMLElement; frames: Loose[]; timing: Loose };
async function moves(run: () => unknown) {
  const seen: Move[] = [];
  const { animate } = proto;
  proto.animate = function (this: HTMLElement, frames: Loose, timing: Loose) {
    seen.push({ el: this, frames, timing });
    return animate.call(this, frames, timing);
  } as never;
  try {
    await run();
  } finally {
    proto.animate = animate;
  }
  return seen;
}

after(() => setTimeout(() => process.exit(), 50));

beforeEach(async () => {
  window.VesperSounds.play = (name) => void played.push(name);
  closeSessionEnd();
  closeLaunchScreen();
  finishArrange(false);
  closeSettings();
  closeQuickMenu();
  closeGameHub();
  setLocale('fr');
  setPref('motion', 'full');
  setPref('sounds', 'auto');
  setPref('poster_badges', true);
  Object.assign(state.globalProfile, { menu_sounds: true, menu_vibrations: true, handheld_mode: false, desktop_only: false });
  state.tvStatus = { ...TV } as never;
  state.night = null as never;
  state.gameMeta = {};
  state.achievements = null as never;
  state.play = { sessions: [], shops: {}, playnite: [] };
  state.held = false;
  replies.resumable_game = null;
  showScreen('home', { fresh: true });
  await settle();
  played = [];
  calls.length = 0;
});

/* Lot 1 : les gestes répondent */

test('S1 : lancer un jeu joue le son et la vibration de lancement, et pas celui de validation', async () => {
  assert.deepEqual(await heard('confirm'), ['press', 'launch']);
  assert.equal(launches(), 1);
  assert.ok(haptics().includes('launch'), 'la manette vibre aussi');
});

test('S1 : même quand la réponse attend de savoir si un autre jeu est ouvert', async () => {
  state.tvStatus.active_game_title = 'Un autre jeu';
  assert.equal((await heard('confirm')).at(-1), 'launch');
  assert.equal(launches(), 1);
});

test('S1 : depuis la Fiche, et pour une application, c’est le même son', async () => {
  openGameHub('steam:1');
  assert.deepEqual(await heard('confirm'), ['launch']);
  closeLaunchScreen();
  closeGameHub();

  const { launchApp } = await js('launch');
  played = [];
  launchApp({ id: 'youtube', title: 'YouTube', image: '', poster: '' }, () => new Promise(() => {}));
  assert.deepEqual(played, ['launch']);
});

test('S2 : la Fiche s’ouvre et se ferme avec ses propres sons', async () => {
  assert.deepEqual(await heard('create'), ['open']);
  assert.equal(state.gameHub.open, true);
  assert.deepEqual(await heard('cancel'), ['close']);
  assert.deepEqual(await heard('down'), ['open'], 'la croix vers le bas aussi');
});

test('S3 : un bouton sans effet répond par le son de butée au lieu de se taire', async () => {
  assert.deepEqual(await heard('cancel'), ['limit'], '○ sur le premier jeu de la première rangée');
  assert.deepEqual(await heard('lt'), ['limit'], 'L2 sur la première rangée');

  openGameHub('steam:1');
  assert.deepEqual(await heard('left'), ['limit'], 'bout de rangée dans la Fiche');
  assert.deepEqual(await heard('lb'), ['limit'], 'aucun jeu avant celui-ci');
  assert.deepEqual(await heard('l3'), ['limit'], 'bouton sans rôle dans la Fiche');
  assert.deepEqual(await heard('right'), ['move'], 'un vrai déplacement garde son son');
  closeGameHub();

  openSettings('global');
  assert.deepEqual(await heard('west'), ['limit'], '□ dans les Réglages');
  assert.deepEqual(await heard('left'), ['limit'], 'rien à gauche des catégories');
  assert.deepEqual(await heard('right'), ['move']);
  assert.deepEqual(await heard('right'), ['limit'], 'rien à droite des lignes');
});

test('S3 : bouton maintenu au bout, un seul choc', async () => {
  openGameHub('steam:1');
  await heard('left');
  calls.length = 0;
  for (let i = 0; i < 4; i++) dispatchControllerAction('left', 'playstation', true);
  await settle();
  assert.deepEqual(haptics(), [], 'la manette ne vibre pas en continu');
});

test('S4 : un interrupteur monte en marche et descend en arrêt', async () => {
  // La première page qui a un interrupteur en marche
  const lit = () => [...document.querySelectorAll<HTMLElement>('#settingsRows .set-row')].findIndex((row) => row.getAttribute('aria-checked') === 'true');
  for (let page = 0; page < 12; page++) {
    openSettings('global', null, page);
    if (lit() >= 0) break;
  }
  Object.assign(state.settings, { zone: 'rows', row: lit() });
  (await js('settings')).renderSettings();
  const row = $('#settingsRows .set-row.focused-row[role="switch"]');
  assert.ok(row, 'la ligne choisie est un interrupteur');
  assert.equal(row!.getAttribute('aria-checked'), 'true');
  assert.deepEqual(await heard('confirm'), ['switchOff']);
  assert.deepEqual(await heard('confirm'), ['switchOn']);
  assert.ok(['switchOn', 'switchOff'].every((name) => window.VesperSounds.names.includes(name)), 'les deux sons existent');
});

/* Lot 2 : la Fiche impeccable */

test('F1 : l’heure de la Fiche garde sa place, même mesurée quand l’accueil a déjà glissé', () => {
  const { getBoundingClientRect } = proto;
  let slid = 0;
  proto.getBoundingClientRect = function (this: Element) {
    const top = (this.id === 'clock' ? 48 : 0) + (this.closest('.tv-stage') ? slid : 0);
    return { left: 900, right: 1000, top, bottom: top + 30, width: 100, height: 30 } as never;
  };
  const top = () => $('#gameHub')!.style.getPropertyValue('--clock-top');
  try {
    openGameHub('steam:1');
    assert.equal(top(), '48px');
    slid = -38; // l'accueil a fini de glisser
    openGameHub('steam:2');
    assert.equal(top(), '48px', 'après L1 / R1');
    window.dispatchEvent(new window.Event('resize'));
    assert.equal(top(), '48px');
  } finally {
    proto.getBoundingClientRect = getBoundingClientRect;
  }
});

test('F2 : l’image s’assombrit en descendant dans la Fiche, animations réduites ou non', async () => {
  for (const motion of ['full', 'reduced']) {
    setPref('motion', motion);
    openGameHub('steam:1');
    const shell = $('#gameHub .hub-shell')!;
    shell.scrollTop = 2000;
    shell.dispatchEvent(new window.Event('scroll'));
    assert.equal($('#gameHub')!.style.getPropertyValue('--hub-veil'), '1.000', motion);
    closeGameHub();
    await settle();
    assert.equal($('#gameHub')!.style.getPropertyValue('--hub-veil'), '', 'remis à zéro une fois partie');
  }
  assert.match(css, /\.hub-scrim::after\s*\{[^}]*opacity:\s*calc\(var\(--hub-veil, 0\) \* 0\.6\)/);
});

test('M1 : refermer la Fiche part de ce qui est à l’écran, et la rouvrir aussitôt garde ses textes', async () => {
  let finish = () => {};
  const { getAnimations } = proto;
  proto.getAnimations = (() => [{ finished: new Promise<void>((ok) => (finish = ok)) }]) as never;
  try {
    openGameHub('steam:1');
    const seen = await moves(() => closeGameHub());
    assert.ok(!seen.some((m) => m.el.id === 'gameHub'), 'aucune animation qui repartirait de « tout visible »');
    assert.ok($('#gameHub .hub-hero'), 'ses textes restent le temps de s’effacer');
    openGameHub('steam:1');
    finish();
    await settle();
    assert.ok($('#gameHub .hub-hero'), 'rouverte entre-temps : rien n’est effacé');
    closeGameHub();
    finish();
    await settle();
    assert.equal($('#gameHub .hub-hero'), null, 'fermée pour de bon : la page est libérée');
  } finally {
    proto.getAnimations = getAnimations;
    closeGameHub();
  }
});

test('F7 : un nombre et son « % » ne se séparent jamais', () => {
  const game = state.games.find((g) => g.id === 'steam:1')!;
  game.details = { steam_review_score: 60, steam_review_desc: 'Bon' } as never;
  setPref('home_info', 'full');
  try {
    renderStage();
    assert.match($('#heroDetails')!.textContent!, /60\u00a0%/);
    openGameHub('steam:1');
    assert.match($('#gameHub .hub-facts')!.textContent!, /60\u00a0%/);
  } finally {
    delete game.details;
    setPref('home_info', 'short');
  }
});

test('F7 : aucun texte de l’appli ne laisse une espace ordinaire devant « % »', () => {
  const sources = ['src/js', 'src/locales'].flatMap((dir) => readdirSync(dir).map((name) => `${dir}/${name}`)).filter((path) => path.endsWith('.ts'));
  const loose = sources.flatMap((path) =>
    readFileSync(path, 'utf8')
      .split(/\r?\n/)
      .filter((line) => /[\d}] %/.test(line.replace(/(^|\s)(\/\/|\/?\*).*$/, '')))
      .map((line) => `${path} : ${line.trim()}`)
  );
  assert.deepEqual(loose, []);
});

test('F8 : une estimation reste une estimation : « ~8 h », jamais « ~8 h 07 »', () => {
  assert.equal(formatAbout(8 * 3600 + 7 * 60), '8 h');
  assert.equal(formatAbout(90 * 60), '1 h 30', 'court : à la demi-heure');
  assert.equal(formatAbout(2 * 3600 + 5 * 60), '2 h');
  assert.equal(formatAbout(42 * 60), '40 min', 'sous une heure : aux cinq minutes');
  assert.equal(formatAbout(59 * 60), '1 h');
});

test('F8 : le temps de jeu n’est écrit qu’une fois dans sa tuile', () => {
  state.gameMeta = { 'steam:1': { times: { main: 23 * 3600 + 420 } } };
  state.play = { sessions: [{ game_id: 'steam:1', title: 'Jeu 1', start: 1000, seconds: 15 * 3600 }], shops: {}, playnite: [] };
  openGameHub('steam:1');
  const tile = text('#gameHub .hub-tiles .hub-tile');
  assert.equal(tile.match(/15 h/g)?.length, 1, tile);
  assert.match(tile, /~8 h/);
  assert.match(tile, /~23 h/);
});

/* Lot 3 : plus rien ne saute */

test('M2 : ouvrir les Réglages efface l’accueil en fondu, sans image vide', () => {
  const rule = css.match(/\.settings-open:not\(\.settings-live\) \.tv-stage\s*\{([^}]*)\}/)![1];
  assert.match(rule, /opacity:\s*0/);
  assert.match(rule, /visibility 0s [^,;]*0\.12s/, 'caché seulement une fois effacé');
});

test('M3 : changer de catégorie dans les Réglages glisse dans le sens du geste, sauf bouton maintenu', async () => {
  openSettings('global');
  const rowsMove = async (action: string, held = false) => {
    await new Promise((ok) => setTimeout(ok, 200)); // deux appuis séparés, pas un défilement
    return (await moves(() => dispatchControllerAction(action, 'playstation', held))).find((m) => m.el.id === 'settingsRows');
  };
  const from = (m: Move | undefined) => parseFloat(m!.frames[0].transform.match(/translateY\((-?[\d.]+)/)![1]);
  assert.ok(from(await rowsMove('down')) > 0, 'la suite vient d’en bas');
  assert.ok(from(await rowsMove('up')) < 0, 'la précédente vient d’en haut');
  const next = await rowsMove('rb');
  assert.ok(from(next) > 0);
  assert.ok(Number(next!.frames[0].opacity) >= 0.3, 'la colonne ne se vide jamais : pas de clignotement');
  assert.equal(await rowsMove('down', true), undefined, 'maintenu : tout droit');
  setPref('motion', 'reduced');
  assert.equal(await rowsMove('down'), undefined, 'animations réduites');
});

test('F3 : croix maintenue, « Ranger… » ne s’écrit plus par-dessus le badge', () => {
  assert.match(css, /\.poster\.is-holding \.poster-marks\s*\{[^}]*opacity:\s*0/);
});

test('F4 : le cadre de la vignette a la largeur de son image', () => {
  assert.match(css, /body\.handheld-mode\) \.hero-note \.moment-picture\s*\{[^}]*width:\s*8\.5rem/);
  assert.doesNotMatch(css, /\.hero-note img\s*\{/);
});

test('F6 : à la manette, « Par défaut » va dans la légende et ne pousse plus les boutons', async () => {
  startArrange();
  const buttons = [...document.querySelectorAll('#arrangeActions > button:not(.pointer-only)')].map((b) => b.getAttribute('data-arrange'));
  assert.deepEqual(buttons, ['confirm', 'cancel', 'west']);
  assert.ok($('#arrangeActions > .pointer-only[data-arrange="north"]'), 'à la souris, le bouton reste');
  assert.match(text('#stageHints'), new RegExp(t('arrange.reset')));
});

const START = 1_700_000_000;
/** Une partie finie depuis assez longtemps pour que la carte réponde */
async function sessionCard({ fresh = false } = {}) {
  const { now } = Date;
  if (!fresh) Date.now = () => now() - 2000;
  try {
    emit('vesper://session-ended', { game_id: 'steam:1', title: 'Jeu 1', start_unix: START, seconds: 3720 });
  } finally {
    Date.now = now;
  }
  await settle();
  assert.ok($('#sessionCard')!.classList.contains('open'));
}
const cardOpen = () => $('#sessionCard')!.classList.contains('open');

test('U1 : sur la carte de fin de partie, ✕ et ○ ferment la carte, et rien d’autre', async () => {
  state.selectedIndex = 1;
  for (const button of ['confirm', 'cancel']) {
    await sessionCard();
    assert.deepEqual(await heard(button), ['back'], button);
    assert.equal(cardOpen(), false);
    assert.equal(launches(), 0, 'le jeu quitté ne repart pas');
    assert.equal(state.selectedIndex, 1, 'l’accueil ne bouge pas');
  }
  assert.equal((await heard('confirm')).at(-1), 'launch', 'l’appui suivant joue');
});

test('U1 : un ✕ encore enfoncé en quittant le jeu ne le relance pas', async () => {
  await sessionCard({ fresh: true });
  await heard('confirm');
  assert.equal(launches(), 0);
  assert.equal(cardOpen(), true, 'et n’efface pas la carte');
});

test('U1 : tant que la carte est là, la légende dit « Fermer » et les boutons de l’accueil s’effacent', async () => {
  await sessionCard();
  assert.equal(text('#stageHints'), 'Fermer');
  assert.ok($('#stageHints [data-pad-btn="cancel"]'));
  assert.match(css, /\.with-pad \.session-open [^{]*\.hero-actions[^{]*\{[^}]*opacity:\s*0/);
  tap('cancel');
  assert.match(text('#stageHints'), new RegExp(t('arrange.hold')), 'la légende de l’accueil revient');
});

test('U1 : au clavier, Entrée et Échap ferment la carte aussi', async () => {
  for (const key of ['Enter', 'Escape']) {
    await sessionCard();
    window.dispatchEvent(new window.KeyboardEvent('keydown', { key }));
    assert.equal(cardOpen(), false, key);
    assert.equal(launches(), 0);
    assert.equal(state.quickMenu.open, false);
  }
});

test('M4 : relancer pendant que l’écran redevient la jaquette part de ce qui est à l’écran', async () => {
  const { animate, getBoundingClientRect } = proto;
  proto.getBoundingClientRect = () => ({ left: 0, right: 100, top: 0, bottom: 100, width: 100, height: 100 }) as never;
  proto.animate = () => ({ cancel() {}, finished: new Promise(() => {}) }) as never;
  try {
    tap('confirm');
    tap('cancel');
    const screen = $('#launchScreen')!;
    assert.ok(screen.classList.contains('from-poster'), 'le retour à la jaquette est en cours');
    screen.style.opacity = '0.4';
    const seen = await moves(() => tap('confirm'));
    assert.equal(screen.classList.contains('from-poster'), false);
    assert.equal($('.poster-flight'), null, 'la jaquette en vol s’en va');
    assert.equal(seen.find((m) => m.el === screen)?.frames[0].opacity, '0.4');
    screen.style.opacity = '';
  } finally {
    Object.assign(proto, { animate, getBoundingClientRect });
  }
});

test('U2 : le Profil compte les jeux à 100 % de la même façon au Résumé et au Mur', async () => {
  state.gameMeta = { 'steam:1': { status: 'platinum' }, 'steam:2': { status: 'platinum' }, 'steam:3': { status: 'completed' } };
  const progress = (id: string, library_id: string | null) => ({ key: id, library_id, title: id, source: 'steam', total: 10, unlocked: 10, last_unlock: 5, image: null });
  state.achievements = { games: [progress('steam:1', 'steam:1'), progress('steam:4', 'steam:4')], recent: [] } as never;
  const { overviewCategory, wallCategory } = await js('profile-home');
  assert.match(wallCategory().note, /3 à 100/);
  const counts = () => overviewCategory().html.replace(/<[^>]+>/g, ' ').replace(/\s+/g, ' ');
  assert.match(counts(), / 3 jeux terminés à 100/);
  assert.match(counts(), / 4 jeux terminés(?! à)/);
  // Fini sur le compte, mais absent de ce PC : le Résumé parle de tout le compte
  state.achievements = { games: [progress('steam:1', 'steam:1'), progress('steam:4', 'steam:4'), progress('steam:99', null)], recent: [] } as never;
  assert.match(counts(), / 4 jeux terminés à 100/);
});

/* L'accueil posé */

test('F5 : entre le logo, la ligne et « Jouer », rien ne s’intercale : la vignette est au-dessus', () => {
  const after = (sel: string) => $(sel)!.nextElementSibling;
  assert.equal(after('#heroNote'), $('main.hero .hero-title'));
  assert.equal(after('main.hero .hero-title'), $('main.hero .hero-meta'));
  assert.equal(after('main.hero .hero-meta'), $('#btnPlay')!.parentElement, 'la ligne reste juste au-dessus des boutons, avec ou sans vignette');
  // Le logo laisse la place à la vignette : la règle suit l'ordre de la page
  assert.match(css, /\.hero-note:not\(\[hidden\]\) ~ \.hero-title \.hero-logo\s*\{[^}]*max-height/);
  assert.doesNotMatch(css, /:has\(~ \.hero-note/);
});

test('F5 : plus haut sur l’image, « Vous en étiez là » garde une ombre douce derrière lui', () => {
  const rule = css.match(/\.hero-note > span::before\s*\{([^}]*)\}/)![1];
  assert.match(rule, /radial-gradient\(closest-side, rgb\(var\(--bg-rgb\) \/ 0\.55\)/, 'sans bord visible');
  assert.match(css, /\.hero-note > span\s*\{[^}]*isolation:\s*isolate/, 'derrière le texte, jamais dessus');
});

test('F5 : d’un jeu à l’autre, « Jouer » ne bouge pas : seuls le logo et la vignette glissent', async () => {
  $('.hero-main')!.classList.remove('hero-enter');
  await heard('right');
  assert.ok($('.hero-main')!.classList.contains('hero-enter'));
  assert.doesNotMatch(css, /\.hero-main\.hero-enter\s*\{/, 'jamais le bloc entier');
  assert.match(css, /\.hero-enter > :is\(\.hero-note, \.hero-title\)\s*\{[^}]*animation:\s*hero-fade-slide/);
  assert.match(css, /\.hero-enter > \.hero-meta\s*\{[^}]*animation:\s*hero-fade /, 'la ligne change en fondu, sur place');
  assert.match(css, /\.reduced-motion :is\([^)]*\.hero-enter > \*/, 'rien en animations réduites');
});

test('F5 : « Voir tout » en bout de rangée garde la place de la ligne « Fiche » : les boutons ne descendent pas', async () => {
  const { forgetHomeRows, getVisibleItems } = await js('games');
  const peek = $('#detailsPeek')!;
  assert.equal(peek.classList.contains('is-idle'), false);
  const { games } = state;
  const fill = (list: typeof games) => {
    state.games = list;
    forgetHomeRows();
  };
  fill([...games, ...Array.from({ length: 30 }, (_, i) => ({ ...games[0], id: `steam:9${i}`, title: `Autre ${i}`, last_played_unix: 100 + i }))]);
  try {
    state.selectedIndex = getVisibleItems().findIndex((item: Loose) => item.kind === 'see-all');
    assert.ok(state.selectedIndex > 0, 'la rangée finit par « Voir tout »');
    renderStage();
    assert.equal(peek.hidden, false, 'sa place reste');
    assert.ok(peek.classList.contains('is-idle'));
  } finally {
    fill(games);
  }
  assert.match(css, /\.details-peek\.is-idle\s*\{[^}]*visibility:\s*hidden/);
  showScreen('library', { fresh: true });
  assert.equal(peek.hidden, true, 'ailleurs, elle n’existe pas');
});

test('F5 : l’étiquette « Réglages télé personnalisés » ne pousse pas la ligne', () => {
  const rule = css.match(/\.override-indicator\s*\{([^}]*)\}/)![1];
  const [, padding] = rule.match(/padding:\s*([\d.]+rem)/)!;
  assert.match(rule, new RegExp(`margin-block:\\s*-${padding.replace('.', '\\.')}`), 'sa hauteur en trop est reprise');
});

test('la note écrite depuis l’accueil reste au-dessus du clavier', () => {
  assert.match(css, /\.keyboard-open \.hero-note:has\(\.hero-note-input\)\s*\{[^}]*position:\s*fixed[^}]*bottom:\s*25rem/);
});

test('G3 : un appui seul montre vite le genre et la description, un défilement attend l’arrêt', async () => {
  const details = $('#heroDetails')!;
  await new Promise((ok) => setTimeout(ok, 720));
  await heard('right');
  assert.ok(details.classList.contains('details-enter') && details.classList.contains('is-single'), 'appui seul');
  await heard('right');
  assert.ok(details.classList.contains('details-enter') && !details.classList.contains('is-single'), 'appuis qui s’enchaînent');
  assert.match(css, /\.hero-details\.details-enter\.is-single\s*\{[^}]*animation-delay:\s*0\.3s/);
});

/* Badges discrets */

test('G1 : le badge entier sur le jeu choisi, un petit signe sur les autres', () => {
  state.gameMeta = { 'steam:1': { status: 'completed' }, 'steam:2': { status: 'platinum' }, 'steam:3': { status: 'playing' } };
  renderStage();
  const badges = [...document.querySelectorAll<HTMLElement>('#gameRail .poster-badge')];
  const badge = (look: string) => badges.find((b) => b.classList.contains(look))!;
  for (const [look, label] of [['is-done', t('home.badge.completed')], ['is-gold', '100']]) {
    assert.ok(badge(look).querySelector('svg'), `${look} a son signe`);
    assert.match(badge(look).querySelector('.poster-badge-text')!.textContent!, new RegExp(label));
  }
  assert.equal(badge('is-playing').querySelector('svg'), null, 'En cours ne se dit que sur le jeu choisi');
  assert.match(css, /\.poster:not\(\.selected\) \.poster-badge-text\s*\{[^}]*display:\s*none/);
  assert.match(css, /\.poster:not\(\.selected\) \.poster-badge:not\(:has\(svg\), \.is-kept\)\s*\{[^}]*opacity:\s*0/);
});

/* G2 : le logo voyage entre l’accueil et la Fiche */

/** Contrôle la fin des animations pour vérifier ce qui se passe en plein vol puis une fois posé */
function mockFlight(rects: Record<string, [number, number, number, number]>) {
  const { getBoundingClientRect, animate } = proto;
  const seen: Move[] = [];
  const pending: (() => void)[] = [];
  const rect = ([left, top, width, height]: [number, number, number, number]) =>
    ({ left, top, width, height, right: left + width, bottom: top + height }) as never;
  proto.getBoundingClientRect = function (this: Element) {
    for (const [sel, box] of Object.entries(rects)) if (this.matches(sel)) return rect(box);
    return getBoundingClientRect.call(this);
  };
  proto.animate = function (this: HTMLElement, frames: Loose, timing: Loose) {
    seen.push({ el: this, frames, timing });
    let done = () => {};
    const finished = new Promise<void>((ok) => (done = ok));
    pending.push(done);
    return { cancel() {}, finished } as never;
  } as never;
  return {
    seen,
    finish: () => {
      for (const done of pending.splice(0)) done();
    },
    restore: () => {
      proto.getBoundingClientRect = getBoundingClientRect;
      proto.animate = animate;
    }
  };
}

test('G2 : ouvrir la Fiche fait voyager le logo sans double logo ni textes superposés', async () => {
  const game = state.games.find((g) => g.id === 'steam:1')!;
  const prevLogo = game.logo_data_url;
  game.logo_data_url = 'data:image/png;base64,iVBORw0KGgo=';
  renderStage();
  const f = mockFlight({ '#heroLogo': [96, 560, 240, 80], '.hub-logo': [96, 300, 300, 100] });
  try {
    openGameHub('steam:1');
    assert.ok(document.body.classList.contains('hub-flight'), 'vol en cours');
    assert.ok($('#heroLogo')!.classList.contains('logo-in-flight'), 'le logo de l’accueil s’efface : jamais deux logos');
    const logoMove = f.seen.find((m) => m.el.classList.contains('hub-logo'));
    assert.ok(logoMove, 'le logo de la Fiche voyage');
    assert.match(String(logoMove!.frames[0].transform), /translate\(0px, 240px\) scale\(0\.8\)/);
    assert.equal(logoMove!.frames.at(-1)!.transform, 'none');

    const stageMove = f.seen.find((m) => m.el.classList.contains('tv-stage'));
    const actionsMove = f.seen.find((m) => m.el.classList.contains('hub-actions'));
    assert.ok(stageMove && actionsMove, 'accueil et Fiche s’enchaînent');
    assert.ok(Number(stageMove!.timing.duration) <= Number(actionsMove!.timing.delay) + 20, 'l’accueil part avant que la Fiche n’arrive');

    const backdropMove = f.seen.find((m) => m.el.classList.contains('hub-backdrop'));
    assert.ok(backdropMove, 'le voile de la Fiche se fond par-dessus l’image qui reste');

    f.finish();
    await settle();
    assert.equal(document.body.classList.contains('hub-flight'), false, 'vol posé');
    assert.equal($('#heroLogo')!.classList.contains('logo-in-flight'), false);
  } finally {
    f.restore();
    game.logo_data_url = prevLogo;
    closeGameHub({ covered: true });
  }
});

test('G2 : fermer la Fiche ramène le logo à l’accueil, et un demi-tour en plein vol reste propre', async () => {
  const game = state.games.find((g) => g.id === 'steam:1')!;
  const prevLogo = game.logo_data_url;
  game.logo_data_url = 'data:image/png;base64,iVBORw0KGgo=';
  renderStage();
  const f = mockFlight({ '#heroLogo': [96, 560, 240, 80], '.hub-logo': [96, 300, 300, 100] });
  try {
    openGameHub('steam:1');
    f.finish();
    await settle();
    f.seen.length = 0;

    closeGameHub();
    assert.ok(!f.seen.some((m) => m.el.id === 'gameHub'), 'M1 respecté : #gameHub n’est pas animé');
    assert.ok(document.body.classList.contains('hub-flight'));
    assert.ok($('#heroLogo')!.classList.contains('logo-in-flight'), 'jamais deux logos au retour');
    const logoMove = f.seen.find((m) => m.el.classList.contains('hub-logo'));
    assert.ok(logoMove, 'le logo repart vers l’accueil');
    assert.match(String(logoMove!.frames.at(-1)!.transform), /translate\(0px, 240px\) scale\(0\.8\)/);
    assert.ok($('#gameHub .hub-hero'), 'les textes restent le temps du retour');

    // Demi-tour en plein vol : la Fiche se rouvre sans effacer ses textes
    openGameHub('steam:1');
    f.finish();
    await settle();
    assert.ok($('#gameHub .hub-hero'), 'rouverte en route : rien n’a disparu');

    // Fermeture complète cette fois
    closeGameHub();
    f.finish();
    await settle();
    assert.equal(document.body.classList.contains('hub-flight'), false);
    assert.equal($('#heroLogo')!.classList.contains('logo-in-flight'), false);
    assert.equal($('#gameHub .hub-hero'), null, 'une fois posé, la Fiche est libérée');
  } finally {
    f.restore();
    game.logo_data_url = prevLogo;
    closeGameHub({ covered: true });
  }
});

test('G2 : pas de vol en animations réduites, depuis la Bibliothèque, en défilement ou entre deux jeux', async () => {
  const game = state.games.find((g) => g.id === 'steam:1')!;
  const prevLogo = game.logo_data_url;
  game.logo_data_url = 'data:image/png;base64,iVBORw0KGgo=';
  renderStage();
  const f = mockFlight({ '#heroLogo': [96, 560, 240, 80], '.hub-logo': [96, 300, 300, 100] });
  try {
    setPref('motion', 'reduced');
    openGameHub('steam:1');
    assert.equal(f.seen.length, 0, 'animations réduites : rien ne bouge');
    closeGameHub({ covered: true });

    setPref('motion', 'full');
    showScreen('library', { fresh: true });
    f.seen.length = 0;
    openGameHub('steam:1');
    assert.equal(f.seen.length, 0, 'depuis la Bibliothèque : fondu simple');
    closeGameHub({ covered: true });

    showScreen('home', { fresh: true });
    openGameHub('steam:1');
    f.finish();
    await settle();
    f.seen.length = 0;

    openGameHub('steam:2');
    assert.equal(f.seen.length, 0, 'L1 / R1 dans la Fiche : pas de vol');
    const shell = $('#gameHub .hub-shell')!;
    shell.scrollTop = 400;
    closeGameHub();
    assert.equal(f.seen.length, 0, 'Fiche descendue : pas de vol au retour');
  } finally {
    f.restore();
    game.logo_data_url = prevLogo;
    closeGameHub({ covered: true });
  }
});

test('G2 : sans logo, c’est le titre écrit qui voyage', async () => {
  const game = state.games.find((g) => g.id === 'steam:1')!;
  const prevLogo = game.logo_data_url;
  game.logo_data_url = '';
  renderStage();
  const f = mockFlight({ '#heroTitle': [96, 560, 300, 60], '.hub-title': [96, 300, 300, 60] });
  try {
    openGameHub('steam:1');
    assert.ok($('#heroTitle')!.classList.contains('logo-in-flight'));
    assert.ok(f.seen.some((m) => m.el.classList.contains('hub-title')));
    f.finish();
    await settle();
    assert.equal($('#heroTitle')!.classList.contains('logo-in-flight'), false);
  } finally {
    f.restore();
    game.logo_data_url = prevLogo;
    closeGameHub({ covered: true });
  }
});

/* G4 : une notification vibre doucement, sauf la nuit */

test('G4 : une notification joue son son et une vibration très légère, coupée la nuit ou si désactivée', () => {
  showNotification({ kind: 'info', title: 'Mise à jour', body: 'Prête' });
  assert.deepEqual(played, ['notify']);
  assert.deepEqual(haptics(), ['move']);

  played = [];
  calls.length = 0;
  showNotification({ kind: 'pad', title: 'Manette connectée', sound: 'padConnect' });
  assert.deepEqual(played, ['padConnect']);
  assert.deepEqual(haptics(), ['move']);

  played = [];
  calls.length = 0;
  state.night = { active: true } as never;
  showNotification({ kind: 'info', title: 'La nuit' });
  assert.deepEqual(played, []);
  assert.deepEqual(haptics(), [], 'coupée la nuit');

  state.night = null as never;
  state.nightLight = { active: true } as never;
  showNotification({ kind: 'info', title: 'Veilleuse' });
  assert.deepEqual(haptics(), [], 'coupée pendant la Veilleuse');

  state.nightLight = null as never;
  state.globalProfile.menu_vibrations = false;
  showNotification({ kind: 'info', title: 'Sans vibration' });
  assert.deepEqual(played, ['notify']);
  assert.deepEqual(haptics(), [], 'respecte le réglage des vibrations');
});

/* G5 : un fondu à la place du trait sous la barre haute de la Fiche */

test('G5 : la barre haute de la Fiche se fond sans trait et efface doucement les tuiles dessous', () => {
  const bar = css.match(/\.hub-sticky-bar\s*\{([^}]*)\}/)![1];
  assert.doesNotMatch(bar, /border-bottom:/, 'plus de trait net');
  const fade = css.match(/\.hub-sticky-bar(?:::before)?\s*\{[^}]*linear-gradient\(180deg,[^;]*transparent\s*100%\)/);
  assert.ok(fade, 'un fondu vers transparent');
  assert.match(css, /\.game-hub\.is-scrolled \.hub-shell\s*\{[^}]*mask-image:\s*linear-gradient\(180deg,\s*transparent/);

  openGameHub('steam:1');
  const hub = $('#gameHub')!;
  const shell = hub.querySelector<HTMLElement>('.hub-shell')!;
  const actions = hub.querySelector<HTMLElement>('.hub-actions')!;
  Object.defineProperty(actions, 'offsetTop', { value: 520, configurable: true });
  Object.defineProperty(actions, 'offsetHeight', { value: 60, configurable: true });
  shell.scrollTop = 450;
  shell.dispatchEvent(new window.Event('scroll'));
  assert.equal(hub.classList.contains('is-scrolled'), false, 'tant que « Jouer » est encore visible, la barre haute reste cachée');
  shell.scrollTop = 570;
  shell.dispatchEvent(new window.Event('scroll'));
  assert.equal(hub.classList.contains('is-scrolled'), true, 'dès que « Jouer » sort de l’écran, la barre haute prend le relais');
  closeGameHub({ covered: true });
});

test('rien n’a échoué en silence', () => {
  assert.deepEqual(errors, []);
});
