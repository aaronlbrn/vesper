// Minuterie : mettre le PC en veille ou l'éteindre plus tard, depuis le Centre de contrôle
import assert from 'node:assert/strict';
import { after, test } from 'node:test';
import { calls, emit, errors, press, replies, settle, state } from './helpers.js';

after(() => setTimeout(() => process.exit(), 50));

const { openQuickMenu, showQuickPage } = await import('../src/js/quick-menu.js');
const $ = (selector: string) => document.querySelector<HTMLElement>(selector);
const rows = () => [...document.querySelectorAll<HTMLElement>('#quickMenu .quick-row')].map((r) => r.textContent.replace(/\s+/g, ' ').trim());
const choose = async (text: string) => {
  const row = [...document.querySelectorAll<HTMLElement>('#quickMenu .quick-row')].find((r) => r.textContent.includes(text));
  assert.ok(row, `« ${text} » dans ${JSON.stringify(rows())}`);
  row.click();
  await settle();
};
const lastCall = (cmd: string) => calls.filter((c) => c.cmd === cmd).at(-1);

test('un délai se choisit depuis l’alimentation', async () => {
  openQuickMenu(null);
  showQuickPage('power');
  await choose('Minuterie');
  assert.equal(state.quickMenu.page, 'timer');
  // Rien en cours : ni fin de jeu, ni fin de téléchargements
  assert.ok(!rows().some((r) => /fin d/.test(r)), JSON.stringify(rows()));
  await choose('30 min');
  const { args } = lastCall('set_power_timer')!;
  assert.deepEqual([args.action, args.until, args.minutes], ['sleep', 'minutes', 30]);
  assert.match(args.warning.title, /veille dans 2 min/i);
  assert.match(args.warning.body, /annuler/);
});

test('la minuterie se voit dans l’en-tête et s’annule', async () => {
  emit('vesper://power-timer', { action: 'sleep', until: 'minutes', seconds_left: 1800 });
  assert.equal($('#powerTimer')!.hidden, false);
  assert.match($('#powerTimer')!.textContent, /30 min/);
  openQuickMenu(null);
  showQuickPage('power');
  assert.match(rows()[0], /Annuler la minuterie.*Veille dans 30 min/);
  await choose('Annuler la minuterie');
  assert.ok(lastCall('cancel_power_timer'));
  emit('vesper://power-timer', null);
  assert.equal($('#powerTimer')!.hidden, true);
  assert.ok(!rows().some((r) => /Annuler la minuterie/.test(r)));
});

test('on peut éteindre à la fin du jeu ou des téléchargements quand il y en a', async () => {
  state.updates = [{ game_id: 'steam:2', title: 'Jeu 2', state: 'downloading' } as never];
  openQuickMenu('Jeu 1');
  showQuickPage('timer');
  await choose('Action');
  assert.ok(rows().some((r) => /Action.*Éteindre/.test(r)), JSON.stringify(rows()));
  await choose('À la fin des téléchargements');
  assert.deepEqual([lastCall('set_power_timer')!.args.action, lastCall('set_power_timer')!.args.until], ['shut_down', 'downloads']);
  showQuickPage('timer');
  await choose('À la fin du jeu');
  assert.equal(lastCall('set_power_timer')!.args.until, 'game');
  emit('vesper://power-timer', { action: 'shut_down', until: 'game', seconds_left: null });
  assert.match($('#powerTimer')!.title, /fin du jeu/);
  assert.equal($('#powerTimer')!.textContent.trim(), '', 'l’en-tête n’a pas la place');
  emit('vesper://power-timer', null);
  state.updates = [];
});

test('retour ramène à l’alimentation', async () => {
  openQuickMenu(null);
  showQuickPage('timer');
  await press('cancel');
  assert.equal(state.quickMenu.page, 'power');
});

test('un refus est expliqué', async () => {
  replies.set_power_timer = () => {
    throw 'Aucun jeu n’est en cours.';
  };
  showQuickPage('timer');
  await choose('30 min');
  assert.match($('#notifStack')!.textContent, /Aucun jeu n’est en cours/);
  delete replies.set_power_timer;
});

test('aucune autre erreur que le refus', () => assert.deepEqual(errors, ['set_power_timer : Aucun jeu n’est en cours.']));

test('sans jeu ouvert, la veille ne pose pas de question : cinq secondes pour annuler', async () => {
  const { GOOD_NIGHT_MS } = await import('../src/js/good-night.js');
  const now = Math.floor(Date.now() / 1000);
  state.play = { sessions: [{ game_id: 'steam:1', title: 'Jeu 1', start: now, seconds: 5400 }], shops: {}, playnite: [] };
  const night = () => $('#goodNight')!.classList;
  const sleeps = () => calls.filter((c) => c.cmd === 'power_action').length;
  openQuickMenu(null);
  showQuickPage('power');
  assert.match(rows()[0], /Mettre en veille/, 'la veille vient en premier');
  await press('confirm');
  assert.equal(state.confirmModal.open, false);
  assert.ok(night().contains('open'));
  assert.match($('#goodNight')!.textContent, /1 h 30 de jeu.*Jeu 1/s);
  // Ni les flèches ni les autres boutons n'agissent derrière
  const { selectedIndex } = state;
  await press('right');
  assert.equal(state.selectedIndex, selectedIndex);
  await press('cancel');
  assert.equal(night().contains('open'), false);
  assert.equal(sleeps(), 0);

  // Croix n'attend pas la fin du compte
  openQuickMenu(null);
  showQuickPage('power');
  await press('confirm', 'confirm');
  assert.ok(night().contains('asleep'));
  await new Promise((r) => setTimeout(r, 1000));
  assert.deepEqual(lastCall('power_action')!.args, { action: 'sleep' });
  assert.equal(night().contains('open'), false, 'au réveil, l’accueil est là');

  // Sans réponse, le PC s'endort tout seul
  openQuickMenu(null);
  showQuickPage('power');
  await press('confirm');
  await new Promise((r) => setTimeout(r, GOOD_NIGHT_MS + 1000));
  assert.equal(sleeps(), 2);
  assert.equal(state.goodNight, null);
});

test('un jeu ouvert : la veille demande toujours', async () => {
  openQuickMenu('Jeu 1');
  showQuickPage('power');
  await choose('Mettre en veille');
  assert.match($('#confirmModal')!.textContent, /Jeu 1 est encore ouvert/);
  assert.equal(state.goodNight, null);
  await press('cancel');
});

test('éteindre et redémarrer : cinq secondes affichées pour annuler', async () => {
  const night = $('#goodNight')!;
  const left = () => $('#goodNightSeconds')!.textContent;
  const sent = () => calls.filter((c) => c.cmd === 'power_action').length;
  const before = sent();
  const open = async (label: string) => {
    openQuickMenu(null);
    showQuickPage('power');
    await choose(label);
  };

  await open('Éteindre le PC');
  assert.equal(state.confirmModal.open, false, 'le compte à rebours remplace la question');
  assert.match(night.textContent!, /Arrêt du PC/);
  assert.equal(night.getAttribute('aria-label'), 'Arrêt du PC…');
  assert.equal(left(), '5');
  await new Promise((r) => setTimeout(r, 1300));
  assert.equal(left(), '4');
  await press('cancel');
  assert.equal(state.goodNight, null);

  // Un double appui ne doit pas éteindre le PC sans laisser le temps d'annuler
  await open('Redémarrer le PC');
  assert.match(night.textContent!, /Redémarrage du PC/);
  assert.doesNotMatch(night.textContent!, /Bonne nuit|À bientôt/);
  await press('confirm');
  assert.equal(night.classList.contains('asleep'), false);
  assert.equal(sent(), before);

  // Passé ce délai, Croix n'attend pas la fin
  await new Promise((r) => setTimeout(r, 1100));
  await press('confirm');
  await new Promise((r) => setTimeout(r, 1000));
  assert.equal(sent(), before + 1);
  assert.deepEqual(lastCall('power_action')!.args, { action: 'restart' });
  assert.ok(night.classList.contains('asleep'), 'l’accueil ne revient pas pendant que Windows se ferme');
  await new Promise((r) => setTimeout(r, 2500));
  await press('confirm');
  assert.equal(state.goodNight, null, 'un arrêt bloqué par une application : un appui rend l’écran');
});

test('sans réponse, le PC s’éteint à la fin du compte ; un refus rend l’écran', async (t) => {
  replies.power_action = () => {
    throw 'Impossible d’éteindre le PC.';
  };
  openQuickMenu(null);
  showQuickPage('power');
  const row = [...document.querySelectorAll<HTMLElement>('#quickMenu .quick-row')].find((r) => r.textContent!.includes('Éteindre le PC'))!;
  // L'horloge est simulée : inutile d'attendre cinq vraies secondes
  t.mock.timers.enable({ apis: ['setTimeout', 'setInterval', 'Date'], now: Date.now() });
  const before = calls.filter((c) => c.cmd === 'power_action').length;
  row.click();
  t.mock.timers.tick(4900);
  assert.equal($('#goodNightSeconds')!.textContent, '1');
  assert.equal($('#goodNight')!.classList.contains('asleep'), false);
  t.mock.timers.tick(100);
  assert.ok($('#goodNight')!.classList.contains('asleep'));
  assert.equal(calls.filter((c) => c.cmd === 'power_action').length, before);
  t.mock.timers.tick(900);
  t.mock.timers.reset();
  await settle();
  assert.deepEqual(lastCall('power_action')!.args, { action: 'shut_down' });
  assert.equal(state.goodNight, null);
  assert.match($('#notifStack')!.textContent!, /Impossible d’éteindre le PC/);
  delete replies.power_action;
});

test('un jeu ouvert : la question d’abord, puis le compte à rebours', async () => {
  const before = calls.filter((c) => c.cmd === 'power_action').length;
  openQuickMenu('Jeu 1');
  showQuickPage('power');
  await choose('Éteindre le PC');
  assert.match($('#confirmModal')!.textContent!, /Jeu 1 est encore ouvert/);
  assert.equal(state.goodNight, null);
  await press('right', 'confirm');
  await settle();
  assert.equal($('#goodNightSeconds')!.textContent, '5');
  await press('cancel');
  assert.equal(calls.filter((c) => c.cmd === 'power_action').length, before);
});

test('sur la télé, la veille y reste ; seul l’arrêt annonce le retour des écrans du bureau', async () => {
  const before = state.tvStatus;
  state.tvStatus = { tv_mode_active: true, notes: [] } as never;
  const message = () => $('#confirmModal')!.textContent;
  openQuickMenu(null);
  showQuickPage('power');
  assert.ok(rows().some((r) => /Mettre en veille.*télé/.test(r)), JSON.stringify(rows()));
  await choose('Mettre en veille');
  assert.ok(state.goodNight, 'aucun écran à rallumer : aucune question');
  await press('cancel');
  openQuickMenu(null);
  showQuickPage('power');
  await choose('Éteindre le PC');
  assert.match($('#goodNight')!.textContent!, /écrans de bureau/, 'dit sous le compte à rebours');
  await press('cancel');
  openQuickMenu(null);
  // Un écran virtuel ne se voit de personne au réveil
  state.tvStatus.stream_mode_active = true;
  showQuickPage('power');
  await choose('Mettre en veille');
  assert.match(message(), /écrans de bureau/);
  await press('cancel');
  state.tvStatus = before;
});

test('laissé seul une heure, le PC s’endort après deux minutes pour l’en empêcher', async () => {
  const { checkIdle, isResting, tickIdle, wakeUp } = await import('../src/js/idle.js');
  const { closeQuickMenu } = await import('../src/js/quick-menu.js');
  closeQuickMenu();
  const before = state.tvStatus;
  state.tvStatus = { tv_mode_active: true, notes: [] } as never;
  document.hasFocus = () => true;
  const later = (minutes: number) => Date.now() + minutes * 60000;
  const asked = () => calls.filter((c) => c.cmd === 'start_idle_sleep').length;
  const status = () => $('#restStatus')!;
  replies.start_idle_sleep = true;

  wakeUp();
  checkIdle(later(70));
  assert.equal(asked(), 0, 'rien sans l’avoir choisi');
  state.globalProfile.idle_sleep = true;
  wakeUp();
  checkIdle(later(57));
  assert.equal(asked(), 0);
  checkIdle(later(58));
  assert.equal(asked(), 1);
  checkIdle(later(59));
  assert.equal(asked(), 1, 'refusé ou non, pas redemandé avant une heure');

  // Le moteur compte : l'écran noir le dit
  emit('vesper://power-timer', { action: 'sleep', until: 'idle', seconds_left: 120 });
  assert.ok(isResting());
  assert.equal(status().hidden, false);
  assert.match(status().textContent, /Veille dans 2 min.*bouton/);
  checkIdle(later(60));
  assert.equal(status().hidden, false, 'l’écran ne redevient pas noir par-dessus');
  const cancelled = calls.filter((c) => c.cmd === 'cancel_power_timer').length;
  await press('right');
  assert.equal(calls.filter((c) => c.cmd === 'cancel_power_timer').length, cancelled + 1);
  assert.equal(state.powerTimer, null);
  assert.equal(isResting(), false);

  // Une minuterie choisie garde la main
  emit('vesper://power-timer', { action: 'sleep', until: 'minutes', seconds_left: 7200 });
  checkIdle(later(65));
  assert.equal(asked(), 1);
  emit('vesper://power-timer', null);

  // Au réveil du PC, l'heure repart de zéro
  wakeUp();
  tickIdle(Date.now());
  tickIdle(later(8 * 60));
  assert.equal(asked(), 1);
  assert.equal(isResting(), false);
  state.globalProfile.idle_sleep = false;
  state.tvStatus = before;
});
