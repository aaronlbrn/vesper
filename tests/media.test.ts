import assert from 'node:assert/strict';
import { after, test } from 'node:test';
import { calls, emit, errors, press, replies, settle, state } from './helpers.js';

after(() => setTimeout(() => process.exit(), 50));

const { showScreen } = await import('../src/js/home.js');
const { siteName } = await import('../src/js/media-apps.js');

globalThis.Event = window.Event;

const app = (id: string, name: string, control: any, extra?: object) => ({
  id, name, control, tagline: '', accent: '#fff', url: `https://${id}`, default_url: `https://${id}`,
  configurable_url: false, installed: control === 'app', launch_kind: 'web', ...extra
});
const LIST = [
  app('youtube_tv', 'YouTube TV', 'remote'),
  app('plex', 'Plex', 'mouse', { configurable_url: true }),
  app('netflix', 'Netflix', 'mouse'),
  app('jellyfin', 'Jellyfin', 'app', { configurable_url: true })
];
replies.media_apps_list = LIST;
replies.launch_media_app = ({ appId }: { appId: any }) => LIST.find((a) => a.id === appId)!.name;

const stage = () => document.getElementById('mediaStage');
const posters = () => [...stage()!.querySelectorAll<HTMLElement>('.poster')];
const chosen = () => stage()!.querySelector<HTMLElement>('.poster.selected .poster-name')!.textContent;
const backdrop = () => document.querySelector<HTMLElement>('.backdrop-img.active')!.getAttribute('src');
const called = (cmd: string) => calls.filter((c) => c.cmd === cmd);
const names = () => posters().map((p) => p.querySelector<HTMLElement>('.poster-name, .see-all-label')!.textContent);
const title = () => stage()!.querySelector<HTMLElement>('.hero-title')!.textContent;
const label = (btn: any) => {
  const glyph = stage()!.querySelector<HTMLElement>(`.hero-actions [data-pad-btn="${btn}"]`);
  return glyph && glyph.parentElement!.textContent.trim();
};
function openAt(index: number) {
  state.layout.hidden_media = [];
  state.mediaApps.index = index;
  showScreen('home');
  showScreen('media');
}

test('l’onglet est dans l’en-tête, et L1 / R1 font le tour des écrans', async () => {
  assert.equal(document.querySelector<HTMLElement>('[data-screen="media"]')!.textContent, 'Multimédia');
  await press('lb', 'lb');
  await settle();
  assert.equal(state.screen, 'media');
  assert.equal(stage()!.hidden, false);
  assert.equal(chosen(), 'YouTube TV');
  await press('lb');
  assert.equal(state.screen, 'library');
  showScreen('media');
  await press('rb', 'rb');
  assert.equal(state.screen, 'home');
  assert.equal(stage()!.hidden, true);
});

test('Rond ramène aux jeux, au même endroit', async () => {
  await press('right');
  const { selectedIndex } = state;
  await press('lb', 'cancel');
  assert.equal(state.screen, 'home');
  assert.equal(state.selectedIndex, selectedIndex);
});

test('chaque application dit ce que fera la manette', async () => {
  showScreen('media');
  await settle();
  state.mediaApps.index = 0;
  showScreen('media');
  for (const label of [
    'Manette : télécommande',
    'Manette : souris',
    'Manette : souris',
    'Manette gérée par l’application'
  ]) {
    assert.ok(stage()!.querySelector<HTMLElement>('.hero-meta')!.textContent.includes(label), label);
    await press('right');
  }
});

test('Disney+, Prime Video et Canal+ sont proposés d’office, chacun avec son dessin', async () => {
  const { mediaPoster } = await import('../src/js/media-art.js');
  const added = ['disney_plus', 'prime_video', 'canal_plus'];
  const drawn = [...added, 'site-inconnu'].map((id) => mediaPoster({ id, accent: '#123456', letter: '' }));
  assert.equal(new Set(drawn).size, 4, 'aucun ne retombe sur le dessin d’un site sans logo');
  state.mediaApps.list = [];
  showScreen('media');
  assert.deepEqual(names().filter((name) => ['Disney+', 'Prime Video', 'Canal+'].includes(name!)), ['Disney+', 'Prime Video', 'Canal+']);
  state.mediaApps.list = LIST as never;
  showScreen('media');
});

test('passer d’une jaquette à l’autre sonne comme les jeux, et le bord aussi', async () => {
  state.mediaApps.index = 0;
  showScreen('media');
  const real = window.VesperSounds.play;
  const played: any[] = [];
  const { menu_sounds } = state.globalProfile;
  window.VesperSounds.play = (name) => played.push(name);
  state.globalProfile.menu_sounds = true;
  await press('right', 'left', 'left');
  window.VesperSounds.play = real;
  state.globalProfile.menu_sounds = menu_sounds;
  assert.deepEqual(played, ['move', 'move', 'limit']);
});

test('des jaquettes comme les jeux : une image chacune, gardée d’un déplacement à l’autre', async () => {
  state.mediaApps.index = 0;
  showScreen('media');
  assert.equal(posters().length, LIST.length + 1, 'et une case pour ajouter');
  const images = posters().slice(0, -1).map((p) => p.querySelector<HTMLElement>('.poster-img')!.getAttribute('src'));
  assert.equal(new Set(images).size, LIST.length, 'chaque application a la sienne');
  const [first] = posters();
  await press('right');
  assert.equal(posters()[0], first, 'sans redessiner la rangée : l’agrandissement reste animé');
  assert.equal(stage()!.querySelectorAll<HTMLElement>('.poster.selected').length, 1);
  assert.equal(stage()!.querySelector<HTMLElement>('.hero-title')!.textContent.trim(), 'Plex');
});

test('le fond plein écran suit l’application choisie, puis rend sa place au jeu', async () => {
  state.mediaApps.index = 0;
  showScreen('media');
  await new Promise((r) => setTimeout(r, 300));
  const first = backdrop();
  assert.ok(first!.startsWith('data:image/svg+xml'));
  await new Promise((r) => setTimeout(r, 300));
  await press('right');
  await new Promise((r) => setTimeout(r, 300));
  assert.notEqual(backdrop(), first);
  showScreen('library');
  showScreen('media');
  const { classList } = document.querySelector<HTMLElement>('.tv-stage')!;
  assert.equal(classList.contains('library-mode'), false);
  assert.equal(document.querySelector<HTMLElement>('.backdrop')!.classList.contains('dimmed'), false);
});

test('Croix ouvre l’application choisie', async () => {
  state.mediaApps.index = 0;
  showScreen('media');
  await press('confirm');
  await settle();
  assert.deepEqual(called('launch_media_app').at(-1)!.args, { appId: 'youtube_tv' });
  await press('right', 'right', 'confirm');
  await settle();
  assert.deepEqual(called('launch_media_app').at(-1)!.args, { appId: 'netflix' });
  assert.equal(called('launch_installed_game').length, 0);
});

test('une application s’ouvre comme un jeu, et l’écran s’efface quand elle est devant', async () => {
  const screen = document.getElementById('launchScreen');
  const { hasFocus } = document;
  document.hasFocus = () => true;
  state.mediaApps.index = 0;
  showScreen('media');
  await press('confirm');
  await settle();
  assert.ok(screen!.classList.contains('open'));
  assert.equal(screen!.querySelector<HTMLElement>('h2')!.textContent, 'YouTube TV');
  assert.match(screen!.textContent, /Bouton PS : ouvrir le Centre de contrôle/);
  window.dispatchEvent(new window.Event('blur'));
  await new Promise((r) => setTimeout(r, 700));
  assert.equal(screen!.classList.contains('open'), false);

  // Rond : on revient, sans rien demander au lanceur de jeux
  await press('confirm', 'cancel');
  assert.equal(screen!.classList.contains('open'), false);
  assert.equal(called('leave_launch').length, 0);

  // Un échec reste écrit, et peut être retenté
  const open = replies.launch_media_app;
  replies.launch_media_app = () => {
    throw 'Aucun navigateur trouvé.';
  };
  await press('confirm');
  await settle();
  assert.match(screen!.textContent, /L’application ne s’est pas ouverte.*Aucun navigateur trouvé/s);
  replies.launch_media_app = open;
  const before = called('launch_media_app').length;
  await press('confirm');
  await settle();
  assert.equal(called('launch_media_app').length, before + 1);
  await press('cancel');
  errors.length = 0;
  document.hasFocus = hasFocus;
});

test('au bout, le choix ne sort pas de la liste, et Haut mène à l’en-tête', async () => {
  state.mediaApps.index = 0;
  await press('up');
  assert.equal(state.zone, 'header');
  assert.ok(document.querySelector<HTMLElement>('[data-screen="media"]')!.classList.contains('nav-focus'));
  assert.ok(document.querySelector<HTMLElement>('.tv-stage')!.classList.contains('header-focus'));
  await press('down');
  assert.equal(state.zone, 'cards');
  assert.equal(chosen(), 'YouTube TV');
  await press('left', 'down');
  assert.equal(chosen(), 'YouTube TV');
  await press('right', 'right', 'right');
  assert.equal(chosen(), 'Jellyfin');
  await press('right', 'right');
  assert.equal(title(), 'Ajouter un site');
  await press('up');
  assert.equal(state.zone, 'header', 'une seule rangée : Haut sort toujours');
});

test('les boutons des jeux ne touchent pas au jeu resté derrière', async () => {
  const before = called('set_game_favorite').length;
  state.mediaApps.index = 0;
  showScreen('media');
  await press('north', 'create', 'lt', 'rt', 'scroll_down');
  assert.equal(called('set_game_favorite').length, before);
  assert.equal(state.settings.mode, null);
  assert.equal(state.gameHub.open, false);
  assert.equal(state.screen, 'media');
});

test('l’adresse du serveur se tape avec le clavier à l’écran', async () => {
  window.prompt = () => assert.fail('impossible à la manette');
  replies.save_media_app_url = ({ appId, url }: { appId: any; url: any }) => LIST.map((a) => (a.id === appId ? { ...a, url } : a));
  showScreen('media');
  state.mediaApps.index = 0;
  await press('right', 'north');
  assert.equal(window.VesperKeyboard.isOpen(), true);
  const input = document.getElementById('mediaUrl');
  assert.equal((input! as HTMLInputElement).value, 'https://plex');
  (input! as HTMLInputElement).value = 'http://192.168.1.20:32400';
  await press('menu');
  await settle();
  assert.deepEqual(called('save_media_app_url').at(-1)!.args, { appId: 'plex', url: 'http://192.168.1.20:32400' });
  assert.equal(document.getElementById('mediaUrl'), null);

  await press('north', 'cancel');
  assert.equal(window.VesperKeyboard.isOpen(), false);
  assert.equal(document.getElementById('mediaUrl'), null, 'Rond annule');
  assert.equal(called('save_media_app_url').length, 1);
  assert.equal(state.screen, 'media');
});

test('Carré masque une application, Create annule', async () => {
  openAt(0);
  assert.equal(label('west'), 'Masquer');
  await press('west');
  assert.deepEqual(names(), ['Plex', 'Netflix', 'Jellyfin', 'Ajouter']);
  assert.equal(chosen(), 'Plex', 'la suivante prend sa place');
  assert.deepEqual(called('save_layout').at(-1)!.args.layout.hidden_media, ['youtube_tv']);
  await press('create');
  assert.deepEqual(names(), ['YouTube TV', 'Plex', 'Netflix', 'Jellyfin', 'Ajouter']);
  assert.equal(chosen(), 'YouTube TV');
  assert.deepEqual(called('save_layout').at(-1)!.args.layout.hidden_media, []);
});

test('la dernière case montre les applications masquées, et Croix les remet', async () => {
  openAt(0);
  await press('west', 'west', 'right', 'right');
  assert.equal(title(), 'Ajouter un site');
  assert.equal(label('north'), 'Applications masquées (2)');
  await press('north');
  assert.deepEqual(names(), ['Netflix', 'Jellyfin', 'YouTube TV', 'Plex', 'Ajouter']);
  assert.equal(chosen(), 'YouTube TV', 'la première masquée est choisie');
  assert.equal(label('west'), null);
  assert.equal(label('confirm'), 'Afficher');
  const launches = called('launch_media_app').length;
  await press('confirm');
  assert.equal(called('launch_media_app').length, launches, 'Croix la remet, sans l’ouvrir');
  assert.deepEqual(state.layout.hidden_media, ['plex']);
  assert.equal(chosen(), 'YouTube TV');
  assert.equal(label('confirm'), 'Ouvrir');
  await press('cancel');
  showScreen('media');
  assert.deepEqual(names(), ['YouTube TV', 'Netflix', 'Jellyfin', 'Ajouter'], 'cachées de nouveau à la visite suivante');
});

test('tout masquer laisse la case Ajouter', async () => {
  openAt(0);
  await press('west', 'west', 'west', 'west');
  assert.deepEqual(names(), ['Ajouter']);
  assert.equal(title(), 'Ajouter un site');
  await press('west', 'left', 'right');
  assert.equal(title(), 'Ajouter un site');
  openAt(0);
});

const ARTE = app('site-1', 'Arte', 'mouse', { url: 'https://arte.tv', default_url: 'https://arte.tv', tagline: 'arte.tv', custom: true });

test('ajouter un site à la manette : l’adresse, puis un nom déjà proposé', async () => {
  replies.save_media_site = () => [...LIST, ARTE];
  openAt(LIST.length);
  await press('confirm');
  assert.equal(window.VesperKeyboard.isOpen(), true);
  const type = (id: string, value: any) => {
    const input = document.getElementById(id);
    (input! as HTMLInputElement).value = value;
    input!.dispatchEvent(new window.Event('input', { bubbles: true }));
  };
  type('mediaUrl', 'arte.tv');
  await press('menu');
  assert.equal(window.VesperKeyboard.isOpen(), true, 'le clavier reste pour le nom');
  assert.equal((document.getElementById('mediaName')! as HTMLInputElement).value, 'Arte');
  await press('menu');
  assert.equal(state.confirmModal.open, true, 'le clavier couvrait le bouton : l’image se demande après le nom');
  assert.match(state.confirmModal.title, /Arte/);
  await press('cancel');
  assert.match(state.confirmModal.title, /Afficher Arte sur Discord/);
  assert.equal(called('save_media_site').length, 0);
  await press('cancel');
  await settle();
  assert.deepEqual(called('save_media_site').at(-1)!.args, { site: { id: '', name: 'Arte', url: 'arte.tv', image: '', on_discord: false }, picture: null });
  assert.equal(window.VesperKeyboard.isOpen(), false);
  assert.equal(chosen(), 'Arte');
  assert.ok(stage()!.querySelector<HTMLElement>('.hero-meta')!.textContent.includes('arte.tv'));
});

test('dans une adresse, la grande touche tape un point ; dans un nom, un espace', async () => {
  replies.media_apps_list = LIST;
  openAt(LIST.length);
  await settle();
  await press('confirm', 'confirm', 'north');
  assert.equal((document.getElementById('mediaUrl')! as HTMLInputElement).value, 'a.');
  assert.equal(document.querySelector<HTMLElement>('.vk-key-space')!.textContent, '.');
  await press('menu', 'north');
  assert.equal((document.getElementById('mediaName')! as HTMLInputElement).value.at(-1), ' ');
  assert.notEqual(document.querySelector<HTMLElement>('.vk-key-space')!.textContent, '.');
  await press('cancel');
});

test('une adresse refusée se corrige sans tout retaper', async () => {
  replies.save_media_site = () => Promise.reject('Adresse incomplète');
  replies.media_apps_list = [...LIST, ARTE];
  openAt(0);
  await settle();
  openAt(LIST.length + 1);
  await press('confirm');
  (document.getElementById('mediaUrl')! as HTMLInputElement).value = 'arte';
  await press('menu', 'menu', 'cancel', 'cancel');
  await settle();
  assert.equal(window.VesperKeyboard.isOpen(), true);
  await press('menu', 'menu');
  await settle();
  assert.equal(state.confirmModal.open, false, 'les questions ne sont posées qu’une fois');
  assert.equal((document.getElementById('mediaUrl')! as HTMLInputElement).value, 'arte');
  assert.ok(document.getElementById('mediaUrl')!.classList.contains('typing'));
  assert.deepEqual(errors.splice(0), ['save_media_site : Adresse incomplète', 'save_media_site : Adresse incomplète']);
  await press('cancel');
  assert.equal(document.getElementById('mediaUrl'), null);
  assert.equal(state.screen, 'media');
});

test('un site ajouté se modifie, ou se retire après confirmation', async () => {
  openAt(LIST.length);
  await settle();
  assert.equal(chosen(), 'Arte');
  assert.equal(label('north'), 'Modifier');
  assert.equal(label('west'), 'Retirer');
  await press('north');
  assert.equal((document.getElementById('mediaUrl')! as HTMLInputElement).value, 'https://arte.tv');
  replies.save_media_site = ({ site }: { site: any }) => [...LIST, { ...ARTE, name: site.name }];
  await press('menu');
  const name = document.getElementById('mediaName');
  assert.equal((name! as HTMLInputElement).value, 'Arte', 'un nom déjà choisi reste');
  (name! as HTMLInputElement).value = 'Arte Concert';
  await press('menu', 'cancel', 'cancel');
  await settle();
  assert.equal(called('save_media_site').at(-1)!.args.site.id, 'site-1');
  assert.equal(chosen(), 'Arte Concert');

  replies.remove_media_site = LIST;
  replies.media_apps_list = LIST;
  await press('west');
  assert.equal(state.confirmModal.open, true);
  assert.equal(called('remove_media_site').length, 0);
  (document.getElementById('btnConfirmOk') as HTMLButtonElement).click();
  await settle();
  assert.deepEqual(called('remove_media_site').at(-1)!.args, { id: 'site-1' });
  assert.deepEqual(names(), ['YouTube TV', 'Plex', 'Netflix', 'Jellyfin', 'Ajouter']);
});

/** Un sélecteur Windows qui rend cette image, et de quoi dessiner dans une page simulée */
function pickable(width: number, height?: number) {
  replies.pick_picture = () => (width ? new ArrayBuffer(8) : new ArrayBuffer(0));
  globalThis.createImageBitmap = async () => ({ width, height }) as never;
  const canvas = window.HTMLCanvasElement.prototype;
  canvas.getContext = () => ({
    drawImage() {}, fillRect() {}, createLinearGradient: () => ({ addColorStop() {} }),
    getImageData: () => ({ data: new Uint8ClampedArray(48 * 48 * 4).fill(255) }) as never
  }) as never;
  canvas.toDataURL = function () {
    return `data:image/webp;base64,${this.width}x${this.height}`;
  };
}

test('à la manette, un site reçoit son image après son nom', async () => {
  replies.media_apps_list = [...LIST, ARTE];
  replies.save_media_site = ({ site }: { site: any }) => [...LIST, { ...ARTE, name: site.name, image: 'abc1' }];
  openAt(0);
  await settle();
  openAt(LIST.length);
  pickable(1600, 900);
  await press('north', 'menu', 'menu', 'right', 'confirm');
  await settle();
  await press('cancel');
  await settle();
  assert.deepEqual(called('save_media_site').at(-1)!.args.picture, { poster: '600x900', wide: '1920x1080' });
  const image = () => posters().at(-2)!.querySelector<HTMLElement>('.poster-img')!.getAttribute('src');
  assert.equal(image(), 'http://vesper-art.localhost/mine/abc1?v=1');

  // Renoncer dans Windows garde l'image déjà là
  pickable(0);
  await press('north', 'menu', 'menu');
  assert.equal((document.getElementById('btnConfirmCancel') as HTMLButtonElement).textContent.trim(), 'Garder l’image');
  await press('right', 'confirm');
  await settle();
  await press('cancel');
  await settle();
  assert.deepEqual([called('save_media_site').at(-1)!.args.site.image, called('save_media_site').at(-1)!.args.picture], ['abc1', null]);
});

test('à la souris, l’image se choisit, se voit et se retire avant d’enregistrer', async () => {
  openAt(LIST.length);
  state.usingPad = false;
  document.getElementById('btnMediaNorth')!.click();
  const shown = () => document.querySelector<HTMLImageElement>('#mediaPicture img');
  assert.equal(shown()!.getAttribute('src'), 'http://vesper-art.localhost/mine/abc1?v=1');
  pickable(500, 500);
  (document.getElementById('btnMediaPicture') as HTMLButtonElement).click();
  await settle();
  assert.equal(shown()!.getAttribute('src'), 'data:image/webp;base64,600x900');
  (document.getElementById('btnMediaNoPicture') as HTMLButtonElement).click();
  assert.equal(shown(), null);
  (document.getElementById('btnSaveMediaUrl') as HTMLButtonElement).click();
  await settle();
  const { site, picture } = called('save_media_site').at(-1)!.args;
  assert.deepEqual([site.image, picture], ['', null]);
  state.usingPad = true;
});

test('un site se montre sur Discord seulement si on le demande', async () => {
  const saved = () => called('save_media_site').at(-1)!.args.site.on_discord;
  const save = async (on_discord: boolean) => {
    replies.save_media_site = [...LIST, { ...ARTE, on_discord }];
    await settle();
  };
  replies.media_apps_list = [...LIST, ARTE];
  openAt(0);
  await settle();
  openAt(LIST.length);

  // À la manette : une question, et annuler ne change rien
  await save(true);
  await press('north', 'menu', 'menu', 'cancel', 'right', 'confirm');
  await settle();
  assert.equal(saved(), true);
  await press('north', 'menu', 'menu', 'cancel');
  assert.equal((document.getElementById('btnConfirmCancel') as HTMLButtonElement).textContent.trim(), 'Continuer d’afficher');
  await press('cancel');
  await settle();
  assert.equal(saved(), true);

  // À la souris : un interrupteur
  state.usingPad = false;
  const flip = () => document.getElementById('btnMediaDiscord')!;
  document.getElementById('btnMediaNorth')!.click();
  assert.equal(flip().getAttribute('aria-checked'), 'true');
  flip().click();
  assert.equal(flip().getAttribute('aria-checked'), 'false');
  await save(false);
  (document.getElementById('btnSaveMediaUrl') as HTMLButtonElement).click();
  await settle();
  assert.equal(saved(), false);

  // Vesper n'envoie rien à Discord : rien à demander
  state.globalProfile.discord_rpc_enabled = false;
  document.getElementById('btnMediaNorth')!.click();
  assert.equal(document.getElementById('btnMediaDiscord'), null);
  (document.getElementById('btnCancelMediaUrl') as HTMLButtonElement).click();
  state.usingPad = true;
  await press('north', 'menu', 'menu', 'cancel');
  await settle();
  assert.equal(state.confirmModal.open, false);
  assert.equal(saved(), false);
  state.globalProfile.discord_rpc_enabled = true;
  replies.media_apps_list = [...LIST, { ...ARTE, image: 'abc1' }];
  openAt(0);
  await settle();
});

test('une image illisible le dit, sans perdre le reste', async () => {
  openAt(LIST.length);
  state.usingPad = false;
  document.getElementById('btnMediaNorth')!.click();
  (document.getElementById('mediaName')! as HTMLInputElement).value = 'Arte 2';
  pickable(10, 10);
  globalThis.createImageBitmap = () => Promise.reject(new Error('format'));
  (document.getElementById('btnMediaPicture') as HTMLButtonElement).click();
  await settle();
  assert.match(document.body.textContent, /Cette image est illisible/);
  assert.equal((document.getElementById('mediaName')! as HTMLInputElement).value, 'Arte 2');
  (document.getElementById('btnCancelMediaUrl') as HTMLButtonElement).click();
  state.usingPad = true;
  replies.media_apps_list = LIST;
  openAt(0);
  await settle();
});

test('sa propre photo de profil : importée, enregistrée, et proposée de nouveau', async () => {
  const { openSettings, closeSettings } = await import('../src/js/settings.js');
  const { avatarChoices } = await import('../src/js/header.js');
  const before = state.profile.avatar;
  replies.save_avatar_picture = 'f00d';
  openSettings('profile', 'avatar');
  document.querySelector<HTMLElement>('.set-row.focused-row')!.click();
  const tile = document.querySelector<HTMLElement>('.pick-import');
  assert.match(tile!.textContent, /Importer/);

  pickable(0);
  tile!.parentElement!.click();
  await settle();
  assert.equal(state.profile.avatar, before, 'renoncer ne change rien');

  pickable(3000, 4000);
  document.querySelector<HTMLElement>('.set-row.focused-row')!.click();
  document.querySelector<HTMLElement>('.pick-import')!.parentElement!.click();
  await settle();
  assert.deepEqual(called('save_avatar_picture').at(-1)!.args, { picture: { poster: '512x512' } });
  assert.equal(state.profile.avatar, 'own:f00d');
  assert.equal(document.querySelector<HTMLImageElement>('#btnProfile img')!.getAttribute('src'), 'http://vesper-art.localhost/mine/f00d?v=1');
  assert.ok(avatarChoices().some((c) => c.value === 'own:f00d'));
  state.profile.avatar = before;
  closeSettings();
});

test('une image entière ou qui remplit, toujours centrée', async () => {
  const { fitted } = await import('../src/js/picture.js');
  assert.deepEqual(fitted({ width: 1600, height: 900 }, { width: 600, height: 900 }), [0, 281.25, 600, 337.5]);
  assert.deepEqual(fitted({ width: 1600, height: 900 }, { width: 600, height: 900 }, true), [-500, 0, 1600, 900]);
});

test('le nom proposé vient de l’adresse', () => {
  for (const [address, name] of [
    ['www.arte.tv', 'Arte'],
    ['https://www.bbc.co.uk/iplayer', 'Bbc'],
    ['tv.sfr.fr', 'Sfr'],
    ['192.168.1.20:8096', '192.168.1.20'],
    ['nas:8096', 'Nas'],
    ['', ''],
    ['https://', '']
  ]) {
    assert.equal(siteName(address), name, address);
  }
});

test('ranger ne touche ni la case Ajouter, ni les applications masquées', async () => {
  openAt(LIST.length);
  const { startHold, startArrange, finishArrange } = await import('../src/js/arrange.js');
  assert.equal(startHold(), false, 'rien à ranger sur la case Ajouter');
  openAt(LIST.length - 1);
  startArrange();
  await press('right');
  assert.deepEqual(names(), ['YouTube TV', 'Plex', 'Netflix', 'Jellyfin', 'Ajouter']);
  posters().at(-1)!.click();
  assert.equal(chosen(), 'Jellyfin');
  finishArrange(false);
});

test('la télécommande n’est pas annoncée comme une souris', () => {
  emit('vesper://pointer', { active: true, profile: 'remote' });
  assert.equal(state.pointer, false);
  emit('vesper://pointer', { active: true, profile: 'media' });
  assert.equal(state.pointer, true);
  emit('vesper://pointer', { active: false, profile: 'standard' });
  assert.equal(state.pointer, false);
});

test('aucune erreur dans l’interface', () => assert.deepEqual(errors, []));

test('dans l’en-tête, l’aide nomme le bouton choisi, même réduit à une icône', async () => {
  showScreen('home');
  state.updates = [{ title: 'A' } as never, { title: 'B' } as never];
  const hint = () => document.getElementById('stageHints')!.textContent;
  await press('up');
  const names = new Set();
  for (let i = 0; i < 14; i++) {
    await press('right');
    const button = document.querySelector<HTMLElement>('#tvHeader .nav-focus');
    const name = button!.getAttribute('aria-label') || button!.textContent.trim();
    assert.ok(name, `${button!.id} n’a pas de nom`);
    assert.ok(hint().includes(name), `« ${name} » absent de « ${hint()} »`);
    names.add(name);
  }
  for (const name of ['Rechercher', 'Ajouter', 'Mises à jour (2)', 'Réglages', 'Centre de contrôle']) {
    assert.ok(names.has(name), `${name} jamais atteint : ${[...names]}`);
  }
  assert.equal((document.getElementById('btnUpdates') as HTMLButtonElement).textContent.trim(), '2');
  state.updates = [];
});

test('l’aide affiche le nom du profil tel quel, sans l’interpréter', async () => {
  showScreen('home');
  const { name } = state.profile;
  state.profile.name = '<b id="pirate">Alex</b>';
  await press('up');
  for (let i = 0; i < 14 && document.querySelector<HTMLElement>('#tvHeader .nav-focus')!.id !== 'btnProfile'; i++) await press('right');
  await press('left', 'right');
  assert.equal(document.getElementById('pirate'), null);
  assert.ok(document.getElementById('stageHints')!.textContent.includes('<b id="pirate">Alex</b>'));
  state.profile.name = name;
});

test('horloge et batteries restent hors de la zone de boutons qui défile', () => {
  for (const id of ['clock', 'padBattery', 'pcBattery', 'powerTimer']) {
    assert.equal(document.getElementById(id)!.closest<HTMLElement>('.tv-header-right'), null, id);
  }
});
