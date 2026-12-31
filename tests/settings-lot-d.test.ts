// Lot D : Réglages et personnalisation (icônes, heure, vignettes, accent, thème du soir, cadre, nouvelles lignes, groupes)
import assert from 'node:assert/strict';
import { after, beforeEach, test } from 'node:test';
import { calls, errors, settle, state, tap } from './helpers.js';

const pad = async (...actions: string[]) => {
  for (const a of actions) {
    tap(a);
    await settle();
  }
};

after(() => setTimeout(() => process.exit(), 50));

const { ACCENTS, accentOfHue, contrast, HUE_STEP, hueOf, readableAccent } = await import('../src/js/accent.js');
const { prefs, setPref } = await import('../src/js/prefs.js');
const { getProfileSettings } = await import('../src/js/profile.js');
const { categoryIcon } = await import('../src/js/setting-icons.js');
const { getGameSettings } = await import('../src/js/settings-game.js');
const { getGlobalSettings, getSettingsPages } = await import('../src/js/settings-global.js');
const { closeSettings, openSettings } = await import('../src/js/settings.js');
const { applyTheme, checkEvening, THEMES } = await import('../src/js/theme.js');

const $ = (sel: string) => document.querySelector<HTMLElement>(sel);
const $$ = (sel: string) => [...document.querySelectorAll<HTMLElement>(sel)];

beforeEach(() => {
  closeSettings();
  state.globalProfile.desktop_only = false;
  state.globalProfile.handheld_mode = false;
  state.globalProfile.dualsense_effects = true;
  state.detectedPadBrand = 'playstation';
  state.profile.theme = 'nuit';
  setPref('accent', 'theme');
  setPref('theme_evening', 'none');
  setPref('frame', 'glow');
  setPref('ambilight', true);
  setPref('boot', true);
  setPref('boot_style', 'full');
  setPref('boot_sound', true);
  setPref('motion', 'auto');
  applyTheme();
});

test('1. Icônes SVG : chaque catégorie des Réglages globaux, d’un jeu et du profil a son icône', () => {
  const globalCats = getGlobalSettings();
  assert.equal(globalCats.length, 8);
  for (const cat of globalCats) {
    assert.match(categoryIcon(cat), /<svg[\s\S]*stroke-width="1\.85"/, `icône manquante : ${cat.label}`);
  }
  const gameCats = getGameSettings(state.games[0]);
  assert.ok(gameCats.length >= 4);
  for (const cat of gameCats) {
    assert.match(categoryIcon(cat), /<svg/, `icône jeu manquante : ${cat.label}`);
  }
  const profileCats = getProfileSettings();
  assert.ok(profileCats.length >= 7);
  for (const cat of profileCats) {
    assert.match(categoryIcon(cat), /<svg/, `icône profil manquante : ${cat.id}`);
  }

  openSettings('global');
  const rendered = $$('#settingsCategories .set-category');
  assert.equal(rendered.length, 8);
  assert.ok(rendered.every((el) => el.querySelector('svg')), 'chaque bouton catégorie affiche son SVG');
});

test('2. Heure et batterie manette affichées en haut à droite des Réglages, sans doublon d’id', () => {
  $('#clock')!.textContent = '21:42';
  const padBat = $('#padBattery')!;
  padBat.hidden = false;
  padBat.querySelector('span')!.textContent = '75 %';

  openSettings('global');
  const status = $('#settingsStatus')!;
  assert.match(status.textContent!, /21:42/);
  assert.match(status.textContent!, /75 %/);
  assert.equal(status.querySelector('#clock'), null, 'id retiré pour éviter les doublons');
  assert.equal(status.querySelector('#padBattery'), null, 'id batterie retiré');
  padBat.hidden = true;
});

test('3. Aperçu des thèmes : vignettes .scene dessinées en CSS et aperçu en direct sans voile', async () => {
  openSettings('global', 'theme');
  await pad('confirm');
  assert.ok(document.body.classList.contains('settings-live'), 'le voile s’efface pendant le choix du thème');
  const scenes = $$('#settingsPickerBody .scene');
  assert.equal(scenes.length, THEMES.length, 'une vignette par thème');
  assert.match(scenes[1].getAttribute('style')!, new RegExp(THEMES[1].bg, 'i'));

  const beforeBg = document.documentElement.style.getPropertyValue('--bg');
  await pad('down');
  assert.equal(document.documentElement.style.getPropertyValue('--bg'), THEMES[1].bg, 'prévisualisé en direct');

  await pad('cancel');
  assert.equal(document.body.classList.contains('settings-live'), false);
  assert.equal(document.documentElement.style.getPropertyValue('--bg'), beforeBg, 'annuler remet le thème d’avant');
});

test('4. Couleur d’accent : thème, 10 couleurs, sur mesure (teinte), contraste >= 4.5, theme_vars et priorité Ambilight', async () => {
  assert.equal(ACCENTS.length, 10, '10 couleurs choisies');

  // Contraste garanti >= 4.5 pour toutes les couleurs et toutes les teintes sur tous les thèmes
  for (const theme of THEMES) {
    for (const { color } of ACCENTS) {
      const safe = readableAccent(color, theme);
      assert.ok(contrast(safe, theme.surface) >= 4.5, `${color} sur ${theme.id}`);
    }
    for (let h = 0; h < 360; h += HUE_STEP) {
      const safe = readableAccent(accentOfHue(h), theme);
      assert.ok(contrast(safe, theme.surface) >= 4.5, `teinte ${h} sur ${theme.id}`);
    }
    // Même une couleur très sombre est éclaircie jusqu'à rester lisible
    const rescued = readableAccent('#1a1a2e', theme);
    assert.ok(contrast(rescued, theme.surface) >= 4.5, `couleur sombre éclaircie sur ${theme.id}`);
  }

  // Ouverture du sélecteur : 12 choix (Thème + 10 couleurs + Sur mesure) + note Ambilight
  openSettings('global', 'accent');
  await pad('confirm');
  assert.equal($$('#settingsPickerBody .pick-option').length, 12);
  assert.match($('#settingsPickerBody .set-note')!.textContent!, /Prendre la couleur du jeu/);

  // Choisir la première couleur (Rubis)
  await pad('right', 'confirm');
  assert.equal(prefs.accent, ACCENTS[0].color);
  assert.equal(document.documentElement.style.getPropertyValue('--accent'), readableAccent(ACCENTS[0].color, THEMES[0]));
  assert.match(document.documentElement.style.getPropertyValue('--accent-rgb'), /^\d+ \d+ \d+$/);
  const vars = JSON.parse(localStorage.getItem('vesper.theme_vars')!) as { accent: string; accentRgb: string };
  assert.equal(vars.accent, document.documentElement.style.getPropertyValue('--accent'));
  assert.equal(vars.accentRgb, document.documentElement.style.getPropertyValue('--accent-rgb'));

  // DualSense reçoit la nouvelle couleur quand Ambilight est désactivé
  setPref('ambilight', false);
  calls.length = 0;
  setPref('accent', ACCENTS[4].color);
  applyTheme();
  await new Promise((r) => setTimeout(r, 180));
  const ledCall = calls.findLast((c) => c.cmd === 'pad_dualsense_lightbar');
  assert.ok(ledCall, 'barre DualSense synchronisée avec la couleur d’accent');

  // Curseur Sur mesure : ouvre le slider de teinte et tourne à la manette
  openSettings('global', 'accent');
  await pad('confirm');
  // Aller à la 12e case (Sur mesure, index 11 = bas x2, droite x3 depuis l'index 0? On part de l'index de ACCENTS[4] = 5)
  state.settings.picker!.index = 11;
  await pad('confirm');
  assert.equal(state.settings.picker!.kind, 'level');
  assert.ok($('[data-accent-hue]'), 'curseur de teinte affiché');
  const startHue = hueOf(prefs.accent);
  await pad('right', 'right');
  assert.equal(hueOf(prefs.accent), (startHue + 2 * HUE_STEP) % 360);
  await pad('confirm');
  assert.equal(state.settings.picker, null);
});

test('5. Thème du soir : appliqué de 20 h à 7 h, jour entre 7 h et 20 h, transition douce sans interrompre un sélecteur', () => {
  const realNow = Date.now;
  try {
    const atHour = (h: number) => new Date(2026, 5, 15, h, 30, 0).getTime();
    setPref('theme_evening', 'crepuscule');

    // Midi : thème de jour (Nuit)
    Date.now = () => atHour(12);
    applyTheme();
    assert.equal(document.documentElement.style.getPropertyValue('--bg'), THEMES[0].bg);

    // 21 h : bascule vers le thème du soir (Crépuscule)
    Date.now = () => atHour(21);
    checkEvening();
    assert.equal(document.documentElement.style.getPropertyValue('--bg'), THEMES[1].bg);

    // 6 h 30 : encore le soir
    Date.now = () => atHour(6);
    checkEvening();
    assert.equal(document.documentElement.style.getPropertyValue('--bg'), THEMES[1].bg);

    // 8 h : retour au jour — mais pas tant qu'un sélecteur est ouvert
    Date.now = () => atHour(8);
    openSettings('global', 'theme');
    state.settings.picker = { kind: 'list', index: 0 } as never;
    checkEvening();
    assert.equal(document.documentElement.style.getPropertyValue('--bg'), THEMES[1].bg, 'ne coupe pas un choix en cours');
    state.settings.picker = null;
    checkEvening();
    assert.equal(document.documentElement.style.getPropertyValue('--bg'), THEMES[0].bg, 'reprend le thème du jour');
  } finally {
    Date.now = realNow;
  }
});

test('6. Style du cadre : prefs.frame -> dataset.frame avec 3 choix et aperçu en direct', async () => {
  assert.equal(document.documentElement.dataset.frame, 'glow');
  openSettings('global', 'frame');
  await pad('confirm');
  assert.equal($$('#settingsPickerBody .pick-option').length, 3);
  await pad('down');
  assert.equal(document.documentElement.dataset.frame, 'thin', 'aperçu en direct');
  await pad('down', 'confirm');
  assert.equal(prefs.frame, 'flat');
  assert.equal(document.documentElement.dataset.frame, 'flat');
});

test('7 & 8. Nouvelles lignes, conditions d’affichage, aides honnêtes, groupes titrés et absence de doublons', () => {
  const rowsOf = (icon: string) => getGlobalSettings().find((c) => c.icon === icon)?.rows || [];
  const pageOf = (id: string) => getSettingsPages().find((p) => p.id === id)!.rows;
  const tvRows = rowsOf('tv');
  const appRows = rowsOf('appearance');
  const homeRows = pageOf('home');
  const bootRows = pageOf('boot');

  // Télé et image : tv_on_pad et quiet_windows présents en mode TV avec aides honnêtes
  const tvOnPad = tvRows.find((r) => r.id === 'tv_on_pad');
  const quietWin = tvRows.find((r) => r.id === 'quiet_windows');
  assert.ok(tvOnPad && quietWin);
  assert.match(tvOnPad.hint!, /réveillent seules/);
  assert.match(quietWin.hint!, /notifications de Windows.*touches rémanentes.*remet tout comme avant/);

  // Masqués en Bureau seul et en Console portable
  const anywhere = () => [...getGlobalSettings(), ...getSettingsPages()].flatMap((c) => c.rows);
  state.globalProfile.desktop_only = true;
  assert.equal(anywhere().some((r) => r.id === 'tv_on_pad' || r.id === 'quiet_windows'), false);
  state.globalProfile.desktop_only = false;
  state.globalProfile.handheld_mode = true;
  assert.equal(anywhere().some((r) => r.id === 'tv_on_pad' || r.id === 'quiet_windows'), false);
  state.globalProfile.handheld_mode = false;

  // guide_hold_switcher : uniquement avec une manette PlayStation
  assert.ok(rowsOf('pad').some((r) => r.id === 'guide_hold_switcher'));
  state.detectedPadBrand = 'xbox';
  assert.equal(rowsOf('pad').some((r) => r.id === 'guide_hold_switcher'), false);
  state.detectedPadBrand = 'playstation';

  // Apparence : aucun petit titre, les détails ont leur page (home_info, backdrop captures, boot, boot_sound, boot_replay)
  assert.deepEqual(appRows.filter((r) => r.group).map((r) => r.group), []);

  const homeInfo = homeRows.find((r) => r.id === 'home_info')!;
  assert.deepEqual(homeInfo.options!.map((o) => o.value), ['full', 'short', 'none']);
  assert.equal(homeInfo.live, 'left', 'panneau à gauche pour laisser voir la droite de l’accueil');

  const backdrop = homeRows.find((r) => r.id === 'backdrop')!;
  assert.ok(backdrop.options!.some((o) => o.value === 'captures'));

  const boot = bootRows.find((r) => r.id === 'boot')!;
  assert.deepEqual(boot.options!.map((o) => o.value), ['full', 'short', 'none']);
  assert.ok(bootRows.some((r) => r.id === 'boot_sound'));
  assert.ok(bootRows.some((r) => r.id === 'boot_replay'));

  // Animations réduites : Revoir le démarrage est masqué
  setPref('motion', 'reduced');
  assert.equal(pageOf('boot').some((r) => r.id === 'boot_replay'), false);
  setPref('motion', 'auto');

  // Notifications : notify (all / important / none)
  const notify = pageOf('notifications').find((r) => r.id === 'notify');
  assert.ok(notify);
  assert.deepEqual(notify.options!.map((o) => o.value), ['all', 'important', 'none']);

  // Le style de l'accueil n'est ni avec l'ordre des rangées, ni avec les détails
  assert.ok(appRows.some((r) => r.id === 'home_look'));
  assert.equal([...pageOf('layout'), ...homeRows].some((r) => r.id === 'home_look'), false);
});

test('aucune erreur imprévue pendant les essais du Lot D', () => assert.deepEqual(errors, []));
