/* Le doigt, surtout sur une console portable : il réveille l'écran, presse les aides du bas, écrit et maintient une jaquette.
   Le clic droit de la souris fait comme ce maintien */
import { arrangeNow } from './arrange.js';
import { pressHint } from './controller.js';
import { openKeyboardFor } from './controller-help.js';
import { chooseShelfInView } from './deals.js';
import { setUsingPad, withFeedback } from './feedback.js';
import { getVisibleItems } from './games.js';
import { chooseInView, openSearch, renderStage } from './home.js';
import { wakeBy } from './idle.js';
import { openGameMenu } from './launch.js';
import { focusModalField } from './library.js';
import { chooseMediaApp, typeMediaField } from './media-apps.js';
import { openSettingsSearch } from './settings.js';
import { state } from './state.js';

const HOLD_MS = 500; // comme sur un téléphone
const SHAKE = 10; // px : un doigt posé bouge toujours un peu
const RAILS = '#gameRail, #mediaRail, .deal-rail, #dealsPage';
const CARDS = '#gameRail .poster, #mediaRail .poster';
const FIELDS = 'input[type="text"], input[type="password"]';

const isFinger = (e: Event) => (e as PointerEvent).pointerType === 'touch' || (e as PointerEvent).pointerType === 'pen';
const isHandheld = () => Boolean(state.globalProfile.handheld_mode);

let ignoring = false; // le toucher en cours a déjà servi : son clic ne compte pas
let onHint: string | null = null; // l'aide sous le doigt quand il s'est posé
let hold: { timer: ReturnType<typeof setTimeout>; x: number; y: number } | null = null;
let swiped: HTMLElement | null = null; // la rangée que le doigt fait défiler

/** Le bouton de l'aide touchée. « LB RB » : celui qu'on touche, ou le deuxième si l'on touche le texte */
function hintAt(target: HTMLElement) {
  const hint = target.closest<HTMLElement>('[data-press]');
  if (!hint) return null;
  const actions = hint.dataset.press!.split(' ');
  const glyph = target.closest<HTMLElement>('[data-pad-btn]');
  return (glyph && actions[[...hint.querySelectorAll('[data-pad-btn]')].indexOf(glyph)]) || actions.at(-1)!;
}

function stop(e: Event) {
  e.preventDefault();
  e.stopImmediatePropagation();
}

export function dropTouchHold() {
  if (hold) clearTimeout(hold.timer);
  hold = null;
}

/** Garder le doigt sur un jeu, ou y faire un clic droit, ouvre son menu ; sur une application, qui n'en a pas besoin, on la range */
function heldOn(card: HTMLElement) {
  if (state.arrange || state.batchMode || state.busyMessage) return;
  if (card.closest('#mediaRail')) {
    state.zone = 'cards';
    chooseMediaApp(Number(card.dataset.mediaIdx));
    arrangeNow();
    return;
  }
  const index = Number(card.dataset.idx);
  const item = getVisibleItems()[index];
  if (!item || item.kind !== 'game') return;
  state.zone = 'cards';
  state.selectedIndex = index;
  renderStage();
  withFeedback('menu', () => openGameMenu(item.game));
}

function startTouchHold(e: PointerEvent) {
  const card = (e.target as HTMLElement).closest<HTMLElement>(CARDS);
  if (!card || !isFinger(e) || !e.isPrimary) return;
  hold = {
    x: e.clientX,
    y: e.clientY,
    timer: setTimeout(() => {
      hold = null;
      ignoring = true;
      heldOn(card);
    }, HOLD_MS)
  };
}

function typeByTouch(input: HTMLInputElement) {
  if (input.classList.contains('typing')) return;
  if (input.id === 'librarySearch') openSearch();
  else if (input.id === 'settingsSearch') openSettingsSearch();
  else if (state.mediaApps.editing) typeMediaField(input);
  else {
    focusModalField(input);
    openKeyboardFor(input);
  }
}

export function bindTouch() {
  window.addEventListener(
    'pointerdown',
    (e) => {
      const target = e.target as HTMLElement;
      dropTouchHold();
      swiped = null;
      onHint = hintAt(target);
      // Comme un bouton de la manette : ce toucher ne fait que réveiller, et compte comme une présence
      ignoring = wakeBy(onHint);
      if (ignoring) stop(e);
      // Le champ ne prend pas la main : Windows montrerait son clavier par-dessus celui de Vesper
      else if (isFinger(e) && isHandheld() && target.closest(FIELDS)) e.preventDefault();
      else startTouchHold(e);
    },
    true
  );
  window.addEventListener('pointermove', (e) => {
    if (hold && Math.hypot(e.clientX - hold.x, e.clientY - hold.y) > SHAKE) dropTouchHold();
  });
  window.addEventListener('pointerup', dropTouchHold);
  // Le navigateur prend le geste pour un défilement
  window.addEventListener('pointercancel', (e) => {
    dropTouchHold();
    if (isFinger(e)) swiped = (e.target as HTMLElement).closest?.<HTMLElement>(RAILS) || null;
  });
  // Vu d'ici, et non de chaque rangée : celles de la Boutique sont redessinées
  document.addEventListener(
    'scrollend',
    (e) => {
      const moved = e.target as HTMLElement;
      const page = moved.id === 'dealsPage'; // le doigt posé sur une rangée peut faire défiler la page
      if (!swiped || (page ? !moved.contains(swiped) : moved !== swiped)) return;
      swiped = null;
      if (page) chooseShelfInView();
      else chooseInView(moved);
    },
    true
  );
  window.addEventListener(
    'click',
    (e) => {
      const real = e.detail > 0; // sinon, c'est Vesper qui clique, pour la manette
      if (real && ignoring) {
        ignoring = false;
        stop(e);
        return;
      }
      // Une console portable a ses boutons sous les pouces, et pas de clavier
      if (isFinger(e) && isHandheld()) setUsingPad(true);
      const target = e.target as HTMLElement;
      const action = hintAt(target);
      // Se poser a pu changer l'écran : ce qui est venu sous le doigt n'est pas ce qu'il visait
      if (action || (real && onHint)) {
        stop(e);
        if (!real || action === onHint) pressHint(action!);
        return;
      }
      const field = isFinger(e) && isHandheld() && target.closest<HTMLInputElement>(FIELDS);
      if (field) typeByTouch(field);
    },
    true
  );
  // Le menu de la page (Actualiser, Imprimer…) n'a rien à faire ici. Dans un champ, il sert à coller
  window.addEventListener('contextmenu', (e) => {
    const target = e.target as HTMLElement;
    if (target.closest('input, textarea')) return;
    e.preventDefault();
    // Le doigt a déjà son appui long, et un clic qui réveille l'écran ne fait que réveiller
    const card = target.closest<HTMLElement>(CARDS);
    if (card && !isFinger(e) && !ignoring) heldOn(card);
  });
}
