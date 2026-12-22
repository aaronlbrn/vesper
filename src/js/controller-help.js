/* Batterie, aide des boutons et clavier à l’écran */
import { invokeBackend } from './backend.js';
import { refreshGlyphs, showToast } from './feedback.js';
import { t } from './i18n.js';
import { prefs } from './prefs.js';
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
  // Le Centre de contrôle a déjà une carte pour ça
  if (isLow(battery) && !isLow(state.padBattery) && !state.quickMenu.open) {
    showToast(t('padhelp.battery_low_toast', { percent: battery.percent }), true, {
      kind: 'battery',
      title: t('padhelp.battery_low_title'),
      body: t('padhelp.battery_low_body', { percent: battery.percent })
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
  return battery.charging ? t('padhelp.battery_charging', { percent: battery.percent }) : `${battery.percent} %`;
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
  return state.detectedPadBrand === 'playstation' ? 'playstation' : 'xbox';
}

export function padLabels(forcePad = false, swapped = prefs.swap_confirm) {
  const labels = labelsOf(forcePad);
  if (!swapped || (!forcePad && !state.usingPad)) return labels;
  return { ...labels, confirm: labels.cancel, cancel: labels.confirm };
}

function labelsOf(forcePad) {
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
  if (padFamily() === 'playstation') {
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
