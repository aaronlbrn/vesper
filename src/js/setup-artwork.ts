/* Premier démarrage : inviter à créer une clé SteamGridDB. Elle se copie sur leur page et Vesper la reprend : rien à taper à la manette */
import { invokeBackend } from './backend.js';
import { showToast } from './feedback.js';
import { t } from './i18n.js';
import { pointerHelpText } from './quick-menu.js';
import { renderSetupWizard } from './setup.js';
import { state } from './state.js';
import type { SetupChoice, SetupQuestion } from './types.js';

const PASTE = 1; // la place de « J'ai copié ma clé »

let checking = false;

export const needsArtworkKey = () => !state.globalProfile.steamgriddb_api_key;

const isArtworkStep = () => state.setupOpen && state.setupStep === 'artwork';

async function openKeyPage() {
  const withPad = state.usingPad;
  try {
    await invokeBackend('open_steamgriddb_page', { withPad });
    if (isArtworkStep()) state.setupFocusIndex = PASTE; // au retour, c'est la suite
    showToast(t('setup.artwork.opening', { help: withPad ? pointerHelpText() : '' }).trim(), false, { kind: 'info' });
  } catch (err) {
    showToast(String(err), true);
  }
}

async function pasteKey(next: () => void) {
  if (checking) return;
  checking = true;
  renderSetupWizard();
  try {
    const saved = await invokeBackend('paste_steamgriddb_key');
    state.globalProfile.steamgriddb_api_key = saved?.global_profile.steamgriddb_api_key ?? null;
    showToast(t('settings.lib.sgdb_saved'), false, { kind: 'success' });
    // « Plus tard » ou Retour pendant la vérification : on est déjà ailleurs
    if (isArtworkStep()) next();
  } catch (err) {
    showToast(String(err), true);
  } finally {
    checking = false;
  }
}

export const artworkChoices = (next: () => void): SetupChoice[] => [
  { title: t('setup.artwork.create'), apply: openKeyPage },
  { title: t('setup.artwork.paste'), apply: () => pasteKey(next) },
  { title: t('setup.later'), apply: next }
];

const ARTWORK_ICON =
  '<svg viewBox="0 0 64 48" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M18 11H9v28h9M46 11h9v28h-9"/><rect x="18" y="5" width="28" height="38" rx="3"/><path d="m18 35 8-9 7 7 5-5 8 8"/><circle cx="37" cy="15" r="3"/></svg>';

export const artworkQuestion = (): SetupQuestion => ({
  icon: ARTWORK_ICON,
  look: 'is-small',
  heading: 'setup.artwork.heading',
  ways: [
    ['SteamGridDB', t('setup.artwork.why')],
    [t('setup.artwork.how_title'), t('setup.artwork.how')]
  ],
  sub: checking ? 'setup.artwork.checking' : 'setup.artwork.sub',
  busy: checking
});
