// Ce qui évite d'y penser : langue gardée en tête, filtres oubliés, choix retenu, nuit qui finit, musique du soir
import assert from 'node:assert/strict';
import { after, beforeEach, test } from 'node:test';
import { calls, errors, replies, settle, state, tap } from './helpers.js';

after(() => setTimeout(() => process.exit(), 50));

const $ = (id: string) => document.getElementById(id);
const pad = async (...actions: string[]) => {
  for (const action of actions) tap(action);
  await settle();
};
const js = (name: string) => import(`../src/js/${name}.js`);
const { showScreen, openSearch } = await js('home');
const { getVisibleItems, setSearchQuery } = await js('games');

beforeEach(() => {
  calls.length = 0;
  state.tvStatus = { tv_mode_active: false, pending_crash_recovery: false, active_game_title: null, last_actions: [] } as never;
  showScreen('home', { fresh: true });
});

// --- Langue

test('la langue de Windows est lue une fois, puis relue quand elle change', async () => {
  const { getLocale, t } = await js('i18n');
  const real = globalThis.navigator;
  let languages = ['de-DE'];
  let reads = 0;
  Object.defineProperty(globalThis, 'navigator', {
    configurable: true,
    value: {
      userAgent: 'Edge',
      get languages() {
        reads++;
        return languages;
      }
    }
  });
  try {
    window.dispatchEvent(new window.Event('languagechange'));
    assert.equal(getLocale(), 'de');
    const once = reads;
    for (let i = 0; i < 50; i++) t('nav.library');
    assert.equal(reads, once, 'chaque texte affiché ne redemande pas la langue');

    languages = ['ja-JP'];
    window.dispatchEvent(new window.Event('languagechange'));
    assert.equal(getLocale(), 'ja');
  } finally {
    Object.defineProperty(globalThis, 'navigator', { configurable: true, value: real });
    window.dispatchEvent(new window.Event('languagechange'));
  }
  assert.equal(getLocale(), 'fr');
});

// --- Recherche

const forgottenFilter = () => {
  state.libraryFilters = { ...state.libraryFilters, status: 'finished' };
};
const titles = () => getVisibleItems().map((item: any) => item.game.title);

test('chercher depuis l’accueil ignore un filtre oublié dans la Bibliothèque', async () => {
  forgottenFilter();
  openSearch();
  await settle();
  setSearchQuery('jeu 2');
  assert.ok(titles().includes('Jeu 2'));
  assert.equal(state.libraryFilters.status, '');
});

test('chercher dans la Bibliothèque garde ses filtres, et propose tous les jeux si rien n’est trouvé', async () => {
  showScreen('library');
  state.activeFilter = 'all';
  forgottenFilter();
  openSearch();
  await settle();
  setSearchQuery('jeu 2');
  assert.deepEqual(titles(), [], 'les filtres choisis restent');
  const actions = () => [...document.querySelectorAll<HTMLElement>('#gameRail [data-empty-action]')];
  assert.equal(actions()[0].textContent, 'Chercher dans tous les jeux');
  actions()[0].click();
  assert.ok(titles().includes('Jeu 2'));
  assert.equal(state.searchQuery, 'jeu 2', 'la recherche reste');

  setSearchQuery('introuvable');
  assert.deepEqual(actions().map((b) => b.textContent), ['Effacer la recherche']);
  setSearchQuery('');
});

// --- Où jouer

const launches = () => calls.filter((c) => c.cmd === 'launch_installed_game').map((c) => c.args.targetMode);
const saved = () => calls.filter((c) => c.cmd === 'save_global_profile').map((c) => c.args.profile.desktop_launch_mode);
const rowsShown = () => [...document.querySelectorAll<HTMLElement>('[data-launch-choice]')];

async function askWhere() {
  state.launching = null;
  state.globalProfile.desktop_launch_mode = 'ask';
  await (await js('launch')).launchGame(state.games.find((g) => g.id === 'steam:2'));
  assert.equal(state.launchModeModal.open, true);
}

test('deux appuis d’affilée sur Valider ne lancent le jeu qu’une fois', async () => {
  const { confirmLaunchModeChoice } = await js('launch');
  await askWhere();
  await Promise.all([confirmLaunchModeChoice(), confirmLaunchModeChoice()]);
  assert.deepEqual(launches(), ['tv']);
});

test('sans cocher « Toujours faire ce choix », rien n’est retenu', async () => {
  await askWhere();
  await pad('confirm');
  assert.deepEqual(launches(), ['tv']);
  assert.deepEqual(saved(), []);
  assert.equal(state.globalProfile.desktop_launch_mode, 'ask');
});

test('« Toujours faire ce choix » retient la réponse, et Vesper ne demande plus', async () => {
  await askWhere();
  assert.match(rowsShown()[2].textContent, /Toujours faire ce choix/);
  assert.equal(rowsShown()[2].getAttribute('aria-checked'), 'false');
  await pad('down', 'down', 'confirm');
  assert.equal(state.launchModeModal.open, true, 'cocher ne lance pas');
  assert.equal(rowsShown()[2].getAttribute('aria-checked'), 'true');
  await pad('up', 'confirm');
  assert.deepEqual(launches(), ['desktop']);
  assert.deepEqual(saved(), ['desktop']);

  state.launching = null;
  await (await js('launch')).launchGame(state.games.find((g) => g.id === 'steam:3'));
  assert.equal(state.launchModeModal.open, false);
  assert.deepEqual(launches(), ['desktop', 'desktop']);
});

test('la case est vide à la question suivante', async () => {
  await askWhere();
  await pad('down', 'down', 'confirm', 'cancel');
  await askWhere();
  assert.equal(rowsShown()[2].getAttribute('aria-checked'), 'false');
  await pad('cancel');
});

test('un choix qui ne peut pas être enregistré n’empêche pas de jouer', async () => {
  replies.save_global_profile = () => Promise.reject('disque plein');
  await askWhere();
  await pad('up', 'confirm', 'down', 'confirm');
  delete replies.save_global_profile;
  assert.deepEqual(launches(), ['tv']);
  assert.equal(state.globalProfile.desktop_launch_mode, 'ask', 'il sera redemandé');
  assert.deepEqual(errors.splice(0), ['save_global_profile : disque plein']);
});

// --- Mode nuit

const at = (day: number, hour: number, minute = 0) => new Date(2026, 2, day, hour, minute).getTime();
let percent = 60;

/** Mode nuit allumé à cette heure, puis la main rendue avec le volume réduit */
async function nightFrom(moment: number, run: (night: typeof import('../src/js/night.js')) => unknown) {
  const { toggleNight } = await js('night');
  const { now } = Date;
  const { hasFocus } = document;
  percent = 60;
  replies.get_volume = () => ({ percent, muted: false });
  replies.change_volume = ({ delta }: { delta: number }) => ({ percent: (percent += delta), muted: false });
  document.hasFocus = () => true;
  Date.now = () => moment;
  try {
    await toggleNight();
    assert.equal(percent, 30);
    await run(await js('night'));
  } finally {
    Date.now = now;
    document.hasFocus = hasFocus;
    state.night = null;
    localStorage.removeItem('vesper.night');
    document.documentElement.classList.remove('night');
  }
}

test('le mode nuit finit seul à 8 h, et rend le volume', () =>
  nightFrom(at(10, 22), (async ({ checkNight }) => {
    await checkNight(at(11, 7, 59));
    assert.ok(state.night);
    await checkNight(at(11, 8));
    assert.equal(state.night, null);
    assert.equal(percent, 60);
    assert.equal(document.documentElement.classList.contains('night'), false);
    assert.equal(localStorage.getItem('vesper.night'), null);
  })));

test('allumé après minuit, il finit le matin même', () =>
  nightFrom(at(11, 1, 30), (async ({ checkNight }) => {
    await checkNight(at(11, 8));
    assert.equal(state.night, null);
  })));

test('en pleine partie ou pendant une musique, il attend : le volume ne monte pas d’un coup', () =>
  nightFrom(at(10, 22), (async ({ checkNight }) => {
    const waits = async (set: () => unknown, undo: () => unknown) => {
      set();
      await checkNight(at(11, 9));
      assert.ok(state.night, String(set));
      assert.equal(percent, 30);
      undo();
    };
    await waits(() => (document.hasFocus = () => false), () => (document.hasFocus = () => true));
    await waits(() => (state.overGame = true), () => (state.overGame = false));
    const { now } = state.music;
    await waits(() => (state.music.now = { playing: true } as never), () => (state.music.now = now));
    await checkNight(at(11, 9));
    assert.equal(state.night, null);
  })));

test('PC éteint la nuit : Vesper s’ouvre le matin en mode normal', () =>
  nightFrom(at(10, 22), (async ({ loadNight }: { loadNight: any }) => {
    state.night = null;
    Date.now = () => at(11, 10);
    loadNight();
    await settle();
    assert.equal(state.night, null);
    assert.equal(percent, 60);
  })));

test('un mode nuit enregistré par une version d’avant finit aussi le matin', () =>
  nightFrom(at(10, 22), (async ({ checkNight, loadNight }: { checkNight: any; loadNight: any }) => {
    localStorage.setItem('vesper.night', JSON.stringify({ from: 60, to: 30 }));
    loadNight();
    await settle();
    assert.ok(state.night);
    await checkNight(at(11, 8));
    assert.equal(state.night, null);
    assert.equal(percent, 60);
  })));

test('le Centre de contrôle dit jusqu’à quand', () =>
  nightFrom(at(10, 22), async () => {
    await pad('guide');
    const seen = [];
    for (let i = 0; i < document.querySelectorAll<HTMLButtonElement>('#quickMenuDock button').length; i++) {
      seen.push($('quickMenuCaption')!.textContent);
      await pad('right');
    }
    assert.ok(seen.includes('Mode nuitJusqu’à 08:00'), seen.join(' | '));
    await pad('cancel');
  }));

// --- Musique d'ambiance

const onDay = (hour: number, minute = 0) => new Date(2026, 2, 10, hour, minute);

test('musique du soir de 20 h à 8 h, celle de la journée le reste du temps', async () => {
  const { ambienceMood } = await js('ambience');
  const { prefs } = await js('prefs');
  assert.equal(ambienceMood(onDay(8)), 'day');
  assert.equal(ambienceMood(onDay(19, 59)), 'day');
  assert.equal(ambienceMood(onDay(20)), 'evening');
  assert.equal(ambienceMood(onDay(3)), 'evening');
  assert.equal(ambienceMood(onDay(7, 59)), 'evening');
  prefs.ambience_mood = 'day';
  assert.equal(ambienceMood(onDay(22)), 'day');
  prefs.ambience_mood = 'evening';
  assert.equal(ambienceMood(onDay(12)), 'evening');
  prefs.ambience_mood = 'auto';
});

/** Une sortie audio qui ne joue rien, mais retient ce qu'on lui demande */
function fakeAudio() {
  const opened: any[] = [];
  const param = () => {
    const p: Record<string, number> = { value: 0 };
    for (const name of ['setValueAtTime', 'linearRampToValueAtTime', 'setTargetAtTime', 'cancelScheduledValues']) p[name] = (() => p) as never;
    return p;
  };
  const node = (ctx: { voices: number }) => () => {
    const n = { gain: param(), frequency: param(), Q: param(), pan: param(), start: () => ctx.voices++, stop() {}, disconnect() {}, connect: (to: AudioNode) => to };
    return n;
  };
  return {
    opened,
    Context: class {
      [part: string]: any;
      constructor() {
        Object.assign(this, { currentTime: 0, sampleRate: 100, voices: 0, closed: false, destination: {} });
        for (const kind of ['Gain', 'BiquadFilter', 'Oscillator', 'StereoPanner', 'Convolver', 'BufferSource', 'DynamicsCompressor']) this[`create${kind}`] = node(((this) as never));
        this.createBuffer = (_channels: number, length: number) => ({ getChannelData: () => new Float32Array(length) });
        opened.push(this);
      }
      close() {
        this.closed = true;
        return Promise.resolve();
      }
    }
  };
}

test('à 20 h, la musique du soir prend le relais sans couper celle de la journée', async (t) => {
  const { checkAmbience } = await js('ambience');
  const { prefs } = await js('prefs');
  const { hasFocus } = document;
  const { now } = Date;
  const { menu_sounds: menuSounds } = state.globalProfile;
  const { opened, Context } = fakeAudio();
  globalThis.AudioContext = Context as never;
  document.hasFocus = () => true;
  state.globalProfile.menu_sounds = true;
  prefs.ambience = true;
  t.mock.timers.enable({ apis: ['setTimeout', 'setInterval'] });
  try {
    Date.now = () => onDay(19, 59).getTime();
    checkAmbience();
    checkAmbience();
    assert.equal(opened.length, 1);
    assert.ok(opened[0].voices > 1, 'elle joue');

    Date.now = () => onDay(20).getTime();
    checkAmbience();
    assert.equal(opened.length, 2);
    assert.equal(opened[0].closed, false, 'les deux se croisent');
    t.mock.timers.tick(10000);
    assert.equal(opened[0].closed, true);
    assert.equal(opened[1].closed, false);

    // Un jeu se lance pendant que les deux se croisent encore
    Date.now = () => onDay(8).getTime();
    checkAmbience();
    state.launching = { id: 'steam:2' } as never;
    checkAmbience();
    t.mock.timers.tick(1000);
    assert.deepEqual(opened.map((c) => c.closed), [true, true, true], 'plus rien ne joue');
  } finally {
    t.mock.timers.reset();
    Date.now = now;
    document.hasFocus = hasFocus;
    state.launching = null;
    state.globalProfile.menu_sounds = menuSounds;
    prefs.ambience = false;
    delete (globalThis as { AudioContext?: unknown }).AudioContext;
  }
});

test('Réglages : la musique du soir se choisit, tant que l’ambiance est allumée', async () => {
  const { getSoundRows } = await js('theme');
  const { prefs } = await js('prefs');
  const row = () => getSoundRows().find((r: any) => r.label === 'Musique du soir');
  prefs.ambience = false;
  assert.equal(row(), undefined);
  prefs.ambience = true;
  assert.equal(row().value, 'auto');
  assert.deepEqual(row().options.map((o: any) => o.value), ['auto', 'day', 'evening']);
  row().set('evening');
  assert.equal(prefs.ambience_mood, 'evening');
  row().set('auto');
  prefs.ambience = false;
});

// --- Version

test('la version de Vesper est écrite en bas des réglages, sur chaque page, et suit le moteur', async () => {
  const { closeSettings, openSettings } = await js('settings');
  const { applyAppUpdateStatus } = await js('app-update');
  const before = state.appUpdate;
  const version = () => ($('settingsVersion')!.hidden ? null : $('settingsVersion')!.textContent);
  openSettings('global');
  applyAppUpdateStatus({ current_version: '1.2.3', state: 'idle' });
  assert.equal(version(), 'Vesper 1.2.3');
  await pad('rb');
  assert.equal(version(), 'Vesper 1.2.3');
  closeSettings();
  openSettings('profile');
  assert.equal(version(), null, 'seulement dans les réglages de Vesper');
  closeSettings();
  applyAppUpdateStatus(before);
});

test('aucune erreur inattendue', () => assert.deepEqual(errors, []));
