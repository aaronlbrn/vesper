/* Premier démarrage sans manette : Vesper l'attend, puis aide à la relier */
import { invokeBackend } from './backend.js';
import { feedback, showToast } from './feedback.js';
import { t } from './i18n.js';
import { goTo, renderSetupWizard, startUsage } from './setup.js';
import { state } from './state.js';
import type { BluetoothDeviceItem } from './backend-types.js';
import type { SetupQuestion } from './types.js';

// Une recherche dure environ 4 secondes : deux minutes suffisent pour lire et trouver les boutons
const MAX_SEARCHES = 30;

const look: { found: BluetoothDeviceItem[]; linking: string | null; status: string } = { found: [], linking: null, status: '' };
let searchId = 0;
let awaited = false;

/** Une console portable a déjà la sienne, et l'assistant refait plus tard n'a rien à présenter */
export const needsPad = () =>
  !state.globalProfile.setup_completed && !state.detectedPadBrand && !state.hardware.xinput_controllers;

/** L'assistant s'ouvre : la manette inconnue qui s'annoncera n'aura encore rien choisi */
export function awaitPad() {
  awaited = needsPad();
}

export const isPadStep = () => state.setupOpen && ['pad', 'pair'].includes(state.setupStep);

/** La manette attendue est là. L'appui qui la présente ne choisit rien */
export function setupPadSeen() {
  const isNew = awaited;
  awaited = false;
  if (isPadStep()) {
    // Elle est là : revenir en arrière mène à la première question, pas à l'attente
    Object.assign(state, { setupStep: 'mode', setupTrail: [] });
    startUsage();
  } else if (!isNew || !state.setupOpen || state.setupStep !== 'mode') return false;
  feedback('confirm');
  renderSetupWizard();
  return true;
}

function tell(status: string) {
  look.status = status;
  if (isPadStep()) renderSetupWizard();
}

async function search() {
  const id = ++searchId;
  const current = () => id === searchId && isPadStep() && state.setupStep === 'pair';
  Object.assign(look, { found: [], linking: null });
  tell('searching');
  for (let i = 0; i < MAX_SEARCHES; i++) {
    let result;
    try {
      result = await invokeBackend('bluetooth_scan');
    } catch (err) {
      if (current()) tell('not_found');
      showToast(String(err), true);
      return;
    }
    if (!current()) return;
    if (!result?.available) return tell('no_bluetooth');
    look.found = result.devices.filter((d) => d.kind === 'gamepad');
    if (look.found.length) {
      state.setupFocusIndex = 0;
      return tell('found');
    }
  }
  tell('not_found');
}

async function link(dev: BluetoothDeviceItem) {
  if (look.linking) return;
  look.linking = dev.name;
  tell('linking');
  try {
    await invokeBackend('bluetooth_pair', { address: dev.address });
    // Chercher encore gênerait la manette qui se connecte
    look.found = [];
    look.linking = null;
    tell('press');
  } catch (err) {
    showToast(String(err), true);
    search();
  }
}

export function padChoices() {
  const skip = { title: t('setup.pad.skip'), apply: startUsage };
  if (state.setupStep === 'pad') {
    return [
      {
        title: t('setup.pad.help'),
        apply: () => {
          goTo('pair');
          search();
        }
      },
      skip
    ];
  }
  return [
    ...look.found.map((dev) => ({ title: t('setup.pair.link', { name: dev.name }), apply: () => link(dev) })),
    ...(['not_found', 'no_bluetooth'].includes(look.status) ? [{ title: t('setup.pair.again'), apply: () => void search() }] : []),
    {
      title: t('setup.pair.windows'),
      apply: () => invokeBackend('open_bluetooth_settings').catch((err) => showToast(String(err), true))
    },
    skip
  ];
}

const PAD_ICON =
  '<svg viewBox="0 0 64 48" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M20 10h24c7 0 11 5 12.5 12l2.3 11c1.2 6-5.3 9-9.3 5l-6-6h-23l-6 6c-4 4-10.5 1-9.3-5l2.3-11C9 15 13 10 20 10z"/><path d="M21 17v8M17 21h8"/><circle cx="43" cy="17.5" r="1.3"/><circle cx="43" cy="24.5" r="1.3"/><circle cx="39.5" cy="21" r="1.3"/><circle cx="46.5" cy="21" r="1.3"/></svg>';

export function padQuestion(): SetupQuestion {
  if (state.setupStep === 'pad') return { icon: PAD_ICON, look: 'is-pad', heading: 'setup.pad.heading', sub: 'setup.pad.sub' };
  return {
    icon: PAD_ICON,
    look: 'is-pad is-small',
    heading: 'setup.pair.heading',
    ways: [
      ['PlayStation', t('setup.pair.playstation')],
      ['Xbox', t('setup.pair.xbox')],
      [t('setup.pair.cable_title'), t('setup.pair.cable')]
    ],
    sub: `setup.pair.${look.status || 'searching'}`,
    vars: { name: look.linking || '' },
    busy: ['searching', 'linking'].includes(look.status)
  };
}
