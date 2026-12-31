/* Le rangement des Réglages : chaque chose à une seule place, et ce qui ouvre une page le dit */
import assert from 'node:assert/strict';
import { after, afterEach, test } from 'node:test';
import { errors, press, state } from './helpers.js';
import type { SettingsRow } from '../src/js/types.js';

const { getGlobalSettings, getSettingsPages } = await import('../src/js/settings-global.js');
const { closeSettings, openSettings } = await import('../src/js/settings.js');
const { prefs } = await import('../src/js/prefs.js');
const { DICTIONARIES, t } = await import('../src/js/i18n.js');

after(() => setTimeout(() => process.exit(), 50));
afterEach(() => {
  closeSettings();
  state.globalProfile.desktop_only = false;
  state.globalProfile.handheld_mode = false;
});

const labels = () => getGlobalSettings().map((c) => c.label);
const ids = (rows: SettingsRow[]) => rows.map((r) => r.id).filter(Boolean) as string[];
const shown = () => [...document.querySelectorAll<HTMLElement>('#settingsRows .set-row')];

test('huit catégories, sans fourre-tout, et environ un écran chacune', () => {
  assert.deepEqual(labels(), ['Général', 'Télé et image', 'Son', 'Manette et clavier', 'Jeux', 'Apparence', 'Accessibilité', 'Aide']);
  for (const { label, rows } of getGlobalSettings()) assert.ok(rows.length <= 10, `${label} : ${rows.length} lignes`);
});

test('dans chaque catégorie, ce qu’on change le plus souvent est en haut, sans petit titre au milieu', () => {
  const ORDER: Record<string, string[]> = {
    general: ['Notifications', 'Allumage et veille du PC', 'Comptes et services', 'Où vous jouez', 'Mises à jour de Vesper', 'Langue', 'Activer ou quitter le plein écran', 'Sauvegarde des réglages', 'Vesper Pro'],
    tv: ['Résolution, fréquence et HDR', 'Quand un jeu se ferme', 'Jeu lancé depuis le Bureau', 'Écran de la télé', 'Écrans du bureau pendant le jeu', 'Passer sur la télé quand la manette s’allume', 'Windows silencieux sur la télé', 'Marges de l’écran'],
    sound: ['Sortie du son', 'Sons de Vesper', 'Volume des effets sonores', 'Musique d’ambiance', 'Volume de la musique d’ambiance', 'Musique du soir', 'Style des sons', 'Son du jeu choisi'],
    pad: ['Vibrations dans les menus', 'Ouvrir Vesper avec la manette', 'Garder PS appuyé pour changer de jeu', 'Barre lumineuse DualSense', 'Boutons affichés', 'Tester la manette', 'Raccourcis clavier', 'Logiciels qui gênent la manette'],
    appearance: ['Thème', 'Boutique de thèmes', 'Style de l’accueil', 'Ce que montre l’accueil', 'Couleurs et cadre', 'Ordre des rangées et des icônes', 'Thème du soir', 'Réduire la lumière bleue le soir', 'Animation de démarrage et écran de veille'],
    accessibility: ['Taille du texte et de l’interface', 'Contraste renforcé', 'Animations', 'Durée des messages', 'Inverser Croix et Rond'],
    games: ['Ajouter des jeux', 'Stockage', 'Clips', 'Collections', 'Abonnements et jeux offerts', 'Actualiser les jeux et les images', 'Émulation', 'Jeux masqués', 'Se souvenir d’où vous en étiez', 'Jouer sur un autre appareil'],
    help: ['Signaler un problème', 'Revoir la visite guidée', 'Refaire l’assistant de premier démarrage', 'Ouvrir les journaux', 'À propos']
  };
  Object.assign(state, { detectedPadBrand: 'playstation' });
  state.globalProfile.menu_sounds = true;
  prefs.sounds = 'auto';
  prefs.ambience = true;
  try {
    for (const { icon, rows } of getGlobalSettings()) {
      assert.deepEqual(rows.map((r) => r.label), ORDER[icon!], icon);
      assert.ok(rows.every((r) => !r.group), icon);
    }
  } finally {
    state.globalProfile.menu_sounds = false;
    prefs.ambience = false;
  }
});

test('sans télé, la catégorie Télé disparaît et rien d’autre ne se perd', () => {
  const elsewhere = () => getGlobalSettings().filter((c) => c.icon !== 'tv').flatMap((c) => ids(c.rows));
  const before = elsewhere();
  for (const mode of ['desktop_only', 'handheld_mode'] as const) {
    state.globalProfile[mode] = true;
    assert.ok(!labels().includes('Télé et image'), mode);
    assert.deepEqual(elsewhere().filter((id) => id !== 'audio'), before.filter((id) => id !== 'audio'), mode);
    assert.ok(elsewhere().includes('usage_mode'), 'on peut revenir à la télé');
    state.globalProfile[mode] = false;
  }
});

test('un réglage n’est qu’à un seul endroit', () => {
  const all = [...getGlobalSettings(), ...getSettingsPages()].flatMap((c) => ids(c.rows));
  assert.deepEqual(all.filter((id, i) => all.indexOf(id) !== i), []);
});

test('chaque page s’ouvre depuis une ligne, qui porte un « › »', async () => {
  const rows = [...getGlobalSettings(), ...getSettingsPages()].flatMap((c) => c.rows);
  const opened = rows.filter((r) => r.page).map((r) => r.id!.replace(/^page-/, ''));
  assert.deepEqual(opened.sort(), getSettingsPages().map((p) => p.id!).sort());

  getGlobalSettings().forEach((category, c) => {
    openSettings('global', null, c);
    category.rows.forEach((row, i) => assert.equal(Boolean(shown()[i].querySelector('.set-more')), Boolean(row.page), row.label));
  });
  openSettings('global', 'page-notifications');
  await press('confirm');
  assert.equal(state.settings.page, 'notifications');
  await press('cancel');
  assert.equal(state.settings.page, null);
  assert.equal(shown()[state.settings.row].dataset.rowKey, 'id:page-notifications', 'Retour ramène sur la même ligne');
});

test('les raccourcis du reste de Vesper mènent toujours à leur ligne', () => {
  for (const id of ['clips', 'resolution', 'buttons', 'igdb', 'sgdb', 'theme_shop', 'home_look', 'shape', 'export', 'tv_margin']) {
    openSettings('global', id);
    const row = shown()[state.settings.row];
    assert.equal(row?.dataset.rowKey, `id:${id}`);
    assert.ok(row.classList.contains('focused-row'), id);
  }
});

test('les textes qui citent un chemin suivent le rangement, dans les neuf langues', () => {
  const PATH: Record<string, string[]> = {
    'gesture.share': ['settings.cat.games', 'settings.cat.clips'],
    'gesture.warn_off': ['settings.cat.gamepad'],
    'setup.capture.sub': ['settings.cat.games', 'settings.cat.clips'],
    'setup.capture.sub_off': ['settings.cat.games', 'settings.cat.clips'],
    'setup.artwork.sub': ['settings.cat.general', 'settings.cat.services'],
    'setup.power.sub': ['settings.cat.general', 'settings.cat.launch'],
    'setup.power.sub_tv': ['settings.cat.general', 'settings.cat.launch'],
    'whatsnew.off': ['settings.cat.general', 'settings.cat.notifications'],
    'whatsnew.own_buttons': ['settings.cat.games', 'settings.cat.clips'],
    'whatsnew.clips_folder': ['settings.cat.games', 'settings.cat.clips'],
    'whatsnew.pad_test': ['settings.cat.gamepad'],
    'whatsnew.transfer': ['settings.cat.general', 'settings.cat.backup'],
    'gameopt.hide_game_hint': ['settings.cat.games', 'settings.lib.hidden']
  };
  for (const [code, words] of Object.entries(DICTIONARIES)) {
    for (const [key, path] of Object.entries(PATH)) {
      const place = [words['settings.title'], ...path.map((k) => words[k])].join(' → ');
      assert.ok(words[key].includes(place), `${code} ${key} : « ${place} » attendu dans « ${words[key]} »`);
    }
    assert.ok(words['settings.accent_note_game'].includes(words['settings.ambilight']), `${code} : le nom cité est celui de la ligne`);
  }
});

test('une aide tient en une ou deux lignes sur la télé', () => {
  // Deux aides disent un risque ou une donnée partagée : rien à y couper
  const longer = ['tv_on_pad', 'quiet_windows', 'export'];
  const rows = getGlobalSettings().flatMap((c) => c.rows).filter((r) => !longer.includes(r.id!));
  for (const { label, hint } of rows) assert.ok((hint || '').length <= 110, `${label} : ${hint}`);
  assert.ok(t('settings.title'));
});

test('aucune erreur', () => assert.deepEqual(errors, []));
