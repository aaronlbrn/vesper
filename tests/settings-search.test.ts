/* Chercher un réglage avec ses mots, dans les neuf langues, à la manette comme au clavier */
import assert from 'node:assert/strict';
import { after, afterEach, test } from 'node:test';
import { errors, press, settle, state } from './helpers.js';

const { getGlobalSettings, getSettingsPages } = await import('../src/js/settings-global.js');
const { closeSettings, openSettings, setSettingsQuery } = await import('../src/js/settings.js');
const { searchEntries, searchSettings } = await import('../src/js/settings-search.js');
const { searchWordsTable } = await import('../src/js/search-words.js');
const { DICTIONARIES, setLocale, t } = await import('../src/js/i18n.js');

after(() => setTimeout(() => process.exit(), 50));
afterEach(() => {
  window.VesperKeyboard.close();
  closeSettings();
  state.usingPad = true;
});
Object.assign(state, { detectedPadBrand: 'playstation' });
state.globalProfile.menu_sounds = true;

const field = document.getElementById('settingsSearch') as HTMLInputElement;
const shown = () => [...document.querySelectorAll<HTMLElement>('#settingsRows .set-row')];
const keys = () => shown().map((row) => row.dataset.rowKey);
const find = (query: string) => searchSettings(query, searchEntries(getGlobalSettings(), getSettingsPages(), () => true)).map(({ row }) => row.id);

/** Dans chaque langue : une phrase, et le réglage qui doit sortir en premier */
const SAID: Record<string, [string, string][]> = {
  fr: [
    ['l’image est coupée sur les bords', 'tv_margin'], ['le son sort du mauvais endroit', 'audio'], ['j’entends rien', 'audio'], ['c’est écrit trop petit', 'density'],
    ['ma manette vibre', 'menu_vibrations'], ['couper la musique', 'ambience'], ['changer de langue', 'language'], ['mal aux yeux', 'dusk'], ['mon jeu rame', 'resolution'],
    ['mode sombre', 'theme'], ['démarrer avec windows', 'power_on'], ['disque plein', 'page-storage'], ['les couleurs sont fades', 'hdr_mode'], ['bouton pour prendre un screenshot', 'gesture_image'],
    ['jeux gratuits', 'free_games'], ['hdr', 'hdr_mode'], ['mes amis sur discord', 'discord_status'], ['touches rémanentes', 'quiet_windows'], ['fond d’écran', 'backdrop'], ['inverser a et b', 'swap_confirm'],
    ['jouer sur mon téléphone', 'page-stream'], ['un jeu a disparu', 'lib_hidden'], ['ça plante', 'report']
  ],
  en: [
    ['picture is cut off at the edges', 'tv_margin'], ['no sound', 'audio'], ['text too small', 'density'], ['controller vibrates', 'menu_vibrations'], ['turn off the music', 'ambience'],
    ['screen too bright at night', 'dusk'], ['game is laggy', 'resolution'], ['dark mode', 'theme'], ['start with windows', 'power_on'], ['disk full', 'page-storage'], ['washed out colors', 'hdr_mode'],
    ['wallpaper', 'backdrop'], ['free games', 'free_games'], ['stick drift', 'pad_test'], ['uninstall a game', 'page-storage'], ['wrong button icons', 'buttons']
  ],
  es: [['la imagen sale cortada', 'tv_margin'], ['no se oye nada', 'audio'], ['letra muy pequeña', 'density'], ['quitar la música', 'ambience'], ['el mando vibra', 'menu_vibrations'], ['modo oscuro', 'theme'], ['disco lleno', 'page-storage'], ['fondo de pantalla', 'backdrop']],
  de: [['das Bild ist abgeschnitten', 'tv_margin'], ['kein Ton', 'audio'], ['Schrift zu klein', 'density'], ['Musik ausschalten', 'ambience'], ['Controller vibriert', 'menu_vibrations'], ['Dunkelmodus', 'theme'], ['Festplatte voll', 'page-storage'], ['Hintergrundbild', 'backdrop']],
  it: [['immagine tagliata ai bordi', 'tv_margin'], ['non sento niente', 'audio'], ['scritte troppo piccole', 'density'], ['togliere la musica', 'ambience'], ['il controller vibra', 'menu_vibrations'], ['modalità scura', 'theme'], ['disco pieno', 'page-storage'], ['sfondo', 'backdrop']],
  pt: [['a imagem está cortada', 'tv_margin'], ['sem som', 'audio'], ['letra muito pequena', 'density'], ['tirar a música', 'ambience'], ['o controle vibra', 'menu_vibrations'], ['modo escuro', 'theme'], ['disco cheio', 'page-storage'], ['papel de parede', 'backdrop']],
  ru: [['изображение обрезано', 'tv_margin'], ['нет звука', 'audio'], ['мелкий шрифт', 'density'], ['выключить музыку', 'ambience'], ['геймпад вибрирует', 'menu_vibrations'], ['тёмная тема', 'theme'], ['диск заполнен', 'page-storage'], ['обои', 'backdrop']],
  ja: [['画面の端が切れています', 'tv_margin'], ['音が出ない', 'audio'], ['文字が小さくて読めない', 'density'], ['音楽を消したい', 'ambience'], ['コントローラーの振動を止めたい', 'menu_vibrations'], ['ダークモードにしたい', 'theme'], ['ディスクの容量がいっぱい', 'page-storage'], ['壁紙', 'backdrop']],
  zh: [['画面显示不全', 'tv_margin'], ['没有声音', 'audio'], ['字太小看不清', 'density'], ['关掉音乐', 'ambience'], ['手柄震动', 'menu_vibrations'], ['深色模式', 'theme'], ['硬盘空间不够', 'page-storage'], ['换壁纸', 'backdrop']]
};

test('dans les neuf langues, une phrase de tous les jours trouve son réglage, en premier', () => {
  const missed: string[] = [];
  for (const [locale, said] of Object.entries(SAID)) {
    setLocale(locale);
    for (const [phrase, id] of said) {
      const found = find(phrase);
      if (found[0] !== id) missed.push(`${locale} « ${phrase} » : ${id} attendu, ${found.join(', ') || 'rien'}`);
    }
  }
  setLocale('fr');
  assert.deepEqual(missed, []);
});

test('chaque exemple proposé mène à son réglage, dans les neuf langues', () => {
  const missed: string[] = [];
  for (const [locale, words] of Object.entries(DICTIONARIES)) {
    setLocale(locale);
    for (const [key, phrase] of Object.entries(words).filter(([k]) => k.startsWith('settings.search_example.'))) {
      const id = key.slice('settings.search_example.'.length);
      const found = find(phrase);
      if (found[0] !== id) missed.push(`${locale} « ${phrase} » : ${id} attendu, ${found.join(', ') || 'rien'}`);
    }
  }
  setLocale('fr');
  assert.deepEqual(missed, []);
});

test('le nom exact d’un réglage le donne en premier, dans les neuf langues', () => {
  const missed: string[] = [];
  for (const locale of Object.keys(DICTIONARIES)) {
    setLocale(locale);
    const entries = searchEntries(getGlobalSettings(), getSettingsPages(), () => true);
    for (const { row } of entries) {
      const found = searchSettings(row.label, entries).map((e) => e.row.label);
      if (!found.slice(0, 3).includes(row.label)) missed.push(`${locale} « ${row.label} » : ${found.join(', ') || 'rien'}`);
    }
  }
  setLocale('fr');
  assert.deepEqual(missed, []);
});

test('accents, majuscules, fautes de frappe et mots pas finis passent', () => {
  for (const [typed, id] of [['DEMARRAGE AUTOMATIQUE', 'power_on'], ['vibrtion', 'menu_vibrations'], ['resolutoin', 'resolution'], ['vibr', 'menu_vibrations'], ['disc', 'discord_status']]) assert.equal(find(typed)[0], id, typed);
  assert.deepEqual(find('zzzzqqq'), []);
  assert.deepEqual(find('   '), []);
  assert.ok(find('son').length <= 8);
});

test('chaque réglage décrit existe, avec ses mots dans les neuf langues', () => {
  const { langs, words } = searchWordsTable();
  assert.deepEqual([...langs].sort(), Object.keys(DICTIONARIES).sort());
  const ids = new Set([...getGlobalSettings(), ...getSettingsPages()].flatMap((c) => c.rows.map((r) => r.id)));
  // Là seulement avec une formule, une application installée, un dossier lu, un code demandé par Windows, ou la musique allumée
  const sometimes = ['xcloud', 'gfn', 'clips_folder', 'wake_password', 'ambience_volume'];
  for (const [id, lines] of Object.entries(words)) {
    assert.ok(ids.has(id) || sometimes.includes(id), `${id} n’existe pas`);
    assert.equal(lines.length, langs.length, id);
    for (const line of lines) assert.ok(line.split(', ').every((word) => word && word === word.trim()), `${id} : ${line}`);
  }
});

test('à la manette : Triangle ouvre le champ et le clavier, puis les réponses se règlent sur place', async () => {
  openSettings('global');
  assert.equal(field.hidden, false);
  await press('north');
  assert.ok(window.VesperKeyboard.isOpen());
  assert.equal(shown().length, 5, 'cinq exemples tant que rien n’est tapé');
  field.value = 'vibration';
  field.dispatchEvent(new window.Event('input', { bubbles: true }));
  assert.equal(keys()[0], 'id:menu_vibrations');
  assert.match(shown()[0].querySelector('small')!.textContent!, /^Manette et clavier · /, 'on lit où c’est rangé');
  await press('menu');
  assert.ok(!window.VesperKeyboard.isOpen());
  assert.equal(state.settings.zone, 'rows');
  const before = Boolean(state.globalProfile.menu_vibrations);
  const order = keys();
  await press('confirm');
  await settle();
  assert.equal(state.globalProfile.menu_vibrations, !before);
  assert.equal(shown()[0].getAttribute('aria-checked'), String(!before));
  assert.deepEqual(keys(), order, 'rien ne bouge sous le cadre');
  await press('up');
  assert.ok(field.classList.contains('focused-row'), 'monter ramène au champ');
  await press('cancel');
  assert.equal(state.settings.page, null);
  assert.equal(field.value, '');
});

test('une page ouverte depuis la recherche y revient', async () => {
  openSettings('global');
  setSettingsQuery('disque plein');
  await press('down', 'confirm');
  assert.equal(state.settings.page, 'storage');
  assert.equal(field.hidden, true);
  await press('cancel');
  assert.equal(state.settings.page, 'search');
  assert.equal(field.value, 'disque plein');
  assert.equal(keys()[0], 'id:page-storage');
});

test('un exemple se choisit, et monter depuis la première catégorie mène au champ', async () => {
  openSettings('global');
  await press('up');
  assert.equal(state.settings.zone, 'search');
  await press('down');
  assert.equal(state.settings.zone, 'categories');
  await press('north', 'cancel');
  assert.equal(state.settings.zone, 'rows');
  await press('confirm');
  assert.equal(field.value, t('settings.search_example.tv_margin'));
  assert.equal(keys()[0], 'id:tv_margin');
});

test('au clavier : « / » place le curseur, Entrée va aux réponses, Échap quitte la recherche', () => {
  state.usingPad = false;
  openSettings('global');
  const type = (key: string) => (document.activeElement || document.body).dispatchEvent(new window.KeyboardEvent('keydown', { key, bubbles: true, cancelable: true }));
  type('/');
  assert.equal(document.activeElement, field);
  assert.equal(document.querySelector('#settingsSearchHint .pad-glyph')!.textContent, '/', 'la touche est écrite en bas');
  field.value = 'langue';
  field.dispatchEvent(new window.Event('input', { bubbles: true }));
  type('Enter');
  assert.notEqual(document.activeElement, field);
  assert.equal(state.settings.zone, 'rows');
  assert.equal(keys()[0], 'id:language');
  type('/');
  type('Escape');
  assert.equal(state.settings.page, null);
  assert.equal(state.settings.mode, 'global', 'les Réglages restent ouverts');
});

test('rien trouvé : le dire, et proposer de le signaler', () => {
  openSettings('global');
  setSettingsQuery('zzzzqqq');
  assert.match(document.querySelector('#settingsRows .set-note')!.textContent!, /Aucun réglage trouvé/);
  assert.deepEqual(keys(), ['id:report']);
});

test('sans Vesper Pro, les réglages du mode Streaming restent derrière leur porte', () => {
  const pages = getSettingsPages();
  const places = searchEntries(getGlobalSettings(), pages, (page) => page !== 'stream');
  assert.ok(places.some(({ row }) => row.id === 'page-stream'));
  assert.ok(!places.some(({ row }) => row.id === 'stream_display'));
});

test('ailleurs que dans les Réglages, pas de champ', () => {
  openSettings('profile');
  assert.equal(field.hidden, true);
});

test('aucune erreur', () => assert.deepEqual(errors, []));
