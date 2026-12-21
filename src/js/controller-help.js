/* Batterie, aide des boutons et clavier à l’écran */
import { invokeBackend } from './backend.js';
import { refreshGlyphs, showToast } from './feedback.js';
import { hasTauri, state } from './state.js';

// Batterie de la manette, quand elle la donne
const LOW_BATTERY = 15;

export async function refreshBattery() {
  if (!hasTauri) return;
  let battery = null;
  try {
    battery = await invokeBackend('pad_battery');
  } catch (_) {}
  const isLow = (b) => Boolean(b && !b.charging && b.percent <= LOW_BATTERY);
  if (isLow(battery) && !isLow(state.padBattery)) {
    showToast(`Batterie de la manette faible (${battery.percent} %) : branchez-la.`, true, {
      kind: 'battery',
      title: 'Batterie de la manette faible',
      body: `${battery.percent} % restants · Branchez la manette`
    });
  }
  state.padBattery = battery;
  const el = document.getElementById('padBattery');
  el.hidden = !battery;
  if (!battery) return;
  el.classList.toggle('low', isLow(battery));
  el.querySelector('i').style.width = `${battery.percent}%`;
  el.querySelector('span').textContent = batteryText(battery);
}

export function batteryText(battery) {
  return `${battery.percent} %${battery.charging ? ', en charge' : ''}`;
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
        title: `Conflit manette possible : ${first.app_name}`,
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
  return state.detectedPadBrand === 'playstation' ? 'playstation' : 'xbox';
}

export function padLabels(forcePad = false) {
  if (!forcePad && !state.usingPad) {
    return {
      guide: 'Centre de contrôle',
      create: 'I',
      menu: 'M',
      confirm: 'Entrée',
      cancel: 'Échap',
      west: 'F',
      north: 'Y',
      lb: 'Q',
      rb: 'E',
      lt: 'Page préc.',
      rt: 'Page suiv.',
      tvCombo: 'Ctrl + Alt + T'
    };
  }
  if (padFamily() === 'playstation') {
    return {
      guide: 'bouton PS',
      create: 'Create',
      menu: 'Options',
      confirm: 'Croix',
      cancel: 'Rond',
      west: 'Carré',
      north: 'Triangle',
      lb: 'L1',
      rb: 'R1',
      lt: 'L2',
      rt: 'R2',
      tvCombo: 'Options + Rond'
    };
  }
  return {
    guide: 'bouton Xbox',
    create: 'Affichage (View)',
    menu: 'Menu',
    confirm: 'A',
    cancel: 'B',
    west: 'X',
    north: 'Y',
    lb: 'LB',
    rb: 'RB',
    lt: 'LT',
    rt: 'RT',
    tvCombo: 'Menu + B'
  };
}

// Aide des boutons en bas d'une fenêtre, avec les icônes de la manette utilisée
export function padHintsHtml(hints) {
  return `<span class="pad-hints">${hints
    .map(
      ([buttons, label]) =>
        `<span>${buttons
          .split(' ')
          .map((b) => `<span class="pad-glyph" data-pad-btn="${b}"></span>`)
          .join('')}${label}</span>`
    )
    .join('')}</span>`;
}

// Clavier à l'écran pour remplir un champ avec la manette
export function openKeyboardFor(input, { onConfirm, onClose } = {}) {
  document.body.classList.add('keyboard-open');
  input.classList.add('typing');
  const done = (next) => () => {
    document.body.classList.remove('keyboard-open');
    input.classList.remove('typing');
    if (next) next();
  };
  window.VesperKeyboard.open({
    value: input.value,
    maxLength: input.maxLength > 0 ? input.maxLength : null,
    secret: input.type === 'password',
    onInput: (value) => {
      input.value = value;
      input.scrollLeft = input.scrollWidth;
      input.dispatchEvent(new Event('input', { bubbles: true }));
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
