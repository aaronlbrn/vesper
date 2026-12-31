/* Batterie, aide des boutons et clavier à l’écran */
import { invokeBackend } from './backend.js';
import { refreshGlyphs, showToast } from './feedback.js';
import { isLowBattery } from './format.js';
import { t } from './i18n.js';
import { prefs } from './prefs.js';
import { hasTauri, state } from './state.js';
import type { KeyboardOptions, PadHint } from './types.js';
import type { PadBattery, PadLevel } from './backend-types.js';

/** La même que par-dessus un jeu (overlay.rs) */
const LOW_IMAGE = 'assets/notifications/pad-battery.svg';

/** Les autres manettes préviennent aussi. Celle qui sert a déjà son message, plus précis */
function tellOtherPads(pads: PadLevel[], inUse: PadBattery | null) {
  const before = state.pads;
  state.pads = pads;
  if (pads.length < 2 || state.quickMenu.open) return;
  const used = JSON.stringify(inUse);
  for (const pad of pads) {
    const known = before.find((other) => other.id === pad.id);
    if (!known || !isLowBattery(pad.battery) || isLowBattery(known.battery) || JSON.stringify(pad.battery) === used) continue;
    const title = t('padhelp.battery_low_title');
    const body = `${pad.name} · ${batteryText(pad.battery!)}`;
    showToast(`${title}. ${body}`, true, { kind: 'battery', title, body, thumb: LOW_IMAGE });
  }
}

/** Batterie de la manette, quand elle la donne */
export async function refreshBattery() {
  if (!hasTauri) return;
  let battery: PadBattery | null = null;
  let pads: PadLevel[] = [];
  try {
    [battery, pads] = await Promise.all([invokeBackend('pad_battery'), invokeBackend('pad_levels').then((list) => list || [])]);
  } catch (_) {}
  tellOtherPads(pads, battery);
  // Le Centre de contrôle a déjà une carte pour ça
  if (isLowBattery(battery) && !isLowBattery(state.padBattery) && !state.quickMenu.open) {
    const { percent, rough } = battery!;
    const title = t('padhelp.battery_low_title');
    const body = rough ? t('padhelp.battery_low_rough') : t('padhelp.battery_low_body', { percent });
    showToast(rough ? `${title}. ${body}` : t('padhelp.battery_low_toast', { percent }), true, { kind: 'battery', title, body, thumb: LOW_IMAGE });
  }
  state.padBattery = battery;
  const el = document.getElementById('padBattery');
  el!.hidden = !battery;
  if (!battery) return;
  el!.classList.toggle('low', isLowBattery(battery));
  el!.querySelector<HTMLElement>('i')!.style.width = `${battery.percent}%`;
  // Quatre niveaux seulement : la jauge les dit déjà
  el!.querySelector<HTMLElement>('span')!.textContent = battery.rough ? '' : batteryText(battery);
  el!.title = t('header.pad_battery_level', { level: batteryText(battery) });
}

/** Une manette Xbox ne donne que quatre niveaux : un mot plutôt qu'un faux pourcentage */
export function batteryText({ percent, charging, rough }: Pick<PadBattery, 'percent' | 'charging' | 'rough'>) {
  if (rough) return t(`padhelp.battery_${percent > 80 ? 'full' : percent > 30 ? 'medium' : percent > 10 ? 'low' : 'empty'}`);
  return charging ? t('padhelp.battery_charging', { percent }) : `${percent}\u00a0%`;
}

export async function checkPadConflicts(announce = false) {
  if (!hasTauri) return state.padConflicts || [];
  try {
    const list = await invokeBackend('pad_conflicts');
    const conflicts = Array.isArray(list) ? list : [];
    const prevKey = (state.padConflicts || []).map((c) => c.id).join(',');
    const nextKey = conflicts.map((c) => c.id).join(',');
    state.padConflicts = conflicts;
    if (announce && conflicts.length && nextKey !== prevKey) {
      const first = conflicts[0];
      showToast(first.advice, false, {
        kind: 'pad',
        title: t('padhelp.conflict_title', { app: first.app_name }),
        body: first.advice
      });
    }
    return conflicts;
  } catch (_) {
    return state.padConflicts || [];
  }
}

export function padFamily() {
  const mode = (state.globalProfile && state.globalProfile.button_style) || 'auto';
  if (mode === 'playstation' || mode === 'playstation_color') return 'playstation';
  if (mode === 'xbox' || mode === 'xbox_color') return 'xbox';
  if (mode === 'nintendo' || mode === 'nintendo_color') return 'nintendo';
  const brand = state.detectedPadBrand;
  return brand === 'playstation' || brand === 'nintendo' ? brand : 'xbox';
}

export function padLabels(forcePad = false, swapped = prefs.swap_confirm, family = padFamily()) {
  const labels = labelsOf(forcePad, family);
  if (!swapped || (!forcePad && !state.usingPad)) return labels;
  return { ...labels, confirm: labels.cancel, cancel: labels.confirm };
}

function labelsOf(forcePad: boolean, family: string) {
  if (!forcePad && !state.usingPad) {
    return {
      guide: t('quick.title'),
      create: 'I',
      menu: 'M',
      confirm: t('padhelp.key.enter'),
      cancel: t('padhelp.key.escape'),
      west: 'F',
      north: 'Y',
      lb: 'Q',
      rb: 'E',
      lt: t('padhelp.key.pgup'),
      rt: t('padhelp.key.pgdn'),
      l3: '/',
      r3: 'T',
      tvCombo: 'Ctrl + Alt + T'
    };
  }
  if (family === 'nintendo') {
    return {
      guide: t('padhelp.nintendo.guide'),
      create: t('padhelp.nintendo.create'),
      menu: t('padhelp.nintendo.menu'),
      confirm: 'A',
      cancel: 'B',
      west: 'Y',
      north: 'X',
      lb: 'L',
      rb: 'R',
      lt: 'ZL',
      rt: 'ZR',
      l3: 'L3',
      r3: 'R3',
      tvCombo: `${t('padhelp.nintendo.menu')} + B`
    };
  }
  if (family === 'playstation') {
    return {
      guide: t('padhelp.ps.guide'),
      create: 'Create',
      menu: 'Options',
      confirm: t('padhelp.ps.confirm'),
      cancel: t('padhelp.ps.cancel'),
      west: t('padhelp.ps.west'),
      north: t('padhelp.ps.north'),
      lb: 'L1',
      rb: 'R1',
      lt: 'L2',
      rt: 'R2',
      l3: 'L3',
      r3: 'R3',
      tvCombo: t('padhelp.ps.tv_combo')
    };
  }
  return {
    guide: t('padhelp.xbox.guide'),
    create: t('padhelp.xbox.create'),
    menu: 'Menu',
    confirm: 'A',
    cancel: 'B',
    west: 'X',
    north: 'Y',
    lb: 'LB',
    rb: 'RB',
    lt: 'LT',
    rt: 'RT',
    l3: 'LS',
    r3: 'RS',
    tvCombo: t('padhelp.xbox.tv_combo')
  };
}

/** Ce que fait une aide touchée, bouton par bouton. La croix et les sticks n'y sont pas : ils n'ont pas un seul sens */
const PRESSES: Record<string, string> = {
  ...Object.fromEntries(['confirm', 'cancel', 'west', 'north', 'lb', 'rb', 'lt', 'rt', 'l3', 'r3', 'menu'].map((name) => [name, name])),
  view: 'create',
  dpad_down: 'down',
  dpad_up: 'up'
};

function pressAttr(buttons: string, press?: string) {
  const actions = press || buttons.split(' ').map((b) => PRESSES[b]).join(' ');
  return buttons.split(' ').every((b) => PRESSES[b]) ? ` data-press="${actions}"` : '';
}

/** Aide des boutons en bas d'une fenêtre, avec les icônes de la manette utilisée. Chacune se touche ou se clique (touch.ts).
    `press`, le troisième mot : ce qu'elle fait, quand ce n'est pas un simple appui sur son bouton */
export function padHintsHtml(hints: PadHint[]) {
  return `<span class="pad-hints">${hints
    .map(
      ([buttons, label, press]) =>
        `<span${pressAttr(buttons, press)}>${buttons
          .split(' ')
          .map((b) => `<span class="pad-glyph" data-pad-btn="${b}"></span>`)
          .join('')}${label}</span>`
    )
    .join('')}</span>`;
}

/** Clavier à l'écran pour remplir un champ avec la manette. `options` : ce que la recherche ajoute, voir openSearch */
export function openKeyboardFor(
  input: HTMLInputElement,
  { onConfirm, onClose, ...options }: Omit<KeyboardOptions, 'onConfirm' | 'onClose'> & { onConfirm?: () => unknown; onClose?: () => unknown } = {}
) {
  document.body.classList.add('keyboard-open');
  document.querySelectorAll('.typing').forEach((other) => other.classList.remove('typing')); // un autre champ, touché avant de fermer
  input.classList.add('typing');
  const done = (next: (() => unknown) | undefined) => () => {
    document.body.classList.remove('keyboard-open');
    input.classList.remove('typing');
    if (next) next();
  };
  const syncSelection = (pos: number) => {
    try {
      if (typeof pos === 'number' && typeof input.setSelectionRange === 'function') {
        input.setSelectionRange(pos, pos);
      }
    } catch (_) {}
  };
  window.VesperKeyboard.open({
    ...options,
    value: input.value,
    maxLength: input.maxLength > 0 ? input.maxLength : null,
    secret: input.type === 'password',
    address: input.getAttribute('inputmode') === 'url',
    onInput: (value, cursor) => {
      input.value = value;
      syncSelection(cursor);
      input.scrollLeft = input.scrollWidth;
      input.dispatchEvent(new Event('input', { bubbles: true }));
    },
    onCursor: (cursor) => {
      syncSelection(cursor);
    },
    onConfirm: done(onConfirm),
    onClose: done(onClose)
  });
  refreshGlyphs();
  input.scrollIntoView({ block: 'center' });
}

export function closeKeyboard() {
  if (window.VesperKeyboard.isOpen()) window.VesperKeyboard.handle('cancel');
}
