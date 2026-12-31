/* Touche Tab : elle parcourt l’écran ouvert et n’en sort pas. Les flèches rendent la main au choix de Vesper */

// Du plus haut au plus bas : seul le premier ouvert compte
const LAYERS = [
  '#tvCheck.open',
  '#goodNight.open',
  '#tourOverlay.open',
  '#yearReview.open',
  '#galaxy.open',
  '#themeShop.open',
  '#padTest.open',
  '#gestureScreen.open',
  '#whoScreen.open',
  '#giftPanel.open',
  '#dealSheet.open',
  '#confirmModal.open',
  '#launchScreen.open',
  '#launchModeModal.open',
  '#libraryModal.open',
  '#setupModal.open',
  '#libraryFilterDrawer.open',
  '#clipViewer.open',
  '#settingsPicker.open',
  'body.settings-open #settingsView',
  '#quickMenu.open',
  'body.hub-open #gameHub'
];
const FOCUSABLE = 'button, input, select, textarea, a[href], [tabindex]';

let tabbing = false;
let last: { layer: HTMLElement | null; index: number } = { layer: null, index: -1 };

export const openLayer = () => LAYERS.map((sel) => document.querySelector<HTMLElement>(sel)).find(Boolean) || null;

const isShown = (el: HTMLElement) => (typeof el.checkVisibility === 'function' ? el.checkVisibility({ visibilityProperty: true }) : true);

const stops = (layer: HTMLElement) =>
  [...layer.querySelectorAll<HTMLElement>(FOCUSABLE)].filter((el) => !(el as HTMLButtonElement).disabled && el.tabIndex >= 0 && isShown(el));

/** Tab ou Maj + Tab. Sur l'accueil, le navigateur s'en charge */
export function moveTab(e: KeyboardEvent) {
  tabbing = true;
  const layer = openLayer();
  if (!layer) {
    last = { layer: null, index: -1 };
    return;
  }
  e.preventDefault();
  const list = stops(layer);
  if (!list.length) return;
  let from = list.indexOf(document.activeElement as HTMLElement);
  // L'écran vient d'être redessiné : on repart du même endroit
  if (from < 0 && last.layer === layer) from = last.index;
  const next = from < 0 ? (e.shiftKey ? list.length - 1 : 0) : (from + (e.shiftKey ? -1 : 1) + list.length) % list.length;
  list[next].focus();
  last = { layer, index: next };
}

/** Entrée ou Espace sur un bouton atteint avec Tab : c'est lui qui répond */
export function tabbedButton() {
  const el = document.activeElement as HTMLElement | null;
  return tabbing && el && el.tagName === 'BUTTON' ? el : null;
}

export function pressTabbed(btn: HTMLElement) {
  const layer = openLayer();
  const index = layer ? stops(layer).indexOf(btn) : -1;
  btn.click();
  if (openLayer() !== layer) return;
  if (btn.isConnected) btn.focus();
  else if (layer && index >= 0) {
    const again = stops(layer)[index];
    if (again) again.focus();
  }
}

/** Flèches, souris ou manette : un seul choix visible à la fois */
export function leaveTab() {
  if (!tabbing) return;
  tabbing = false;
  last = { layer: null, index: -1 };
  const el = document.activeElement as HTMLElement | null;
  if (el && el.tagName === 'BUTTON') el.blur();
}
