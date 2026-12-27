/* Allumage : du bouton du PC à l'accueil de Vesper (autostart.rs et sign_in.rs). Rien n'est actif sans l'avoir choisi */
import { invokeBackend } from './backend.js';
import { openConfirmModal } from './confirm.js';
import { setBusy, showToast } from './feedback.js';
import { t } from './i18n.js';
import { refreshSettings } from './settings.js';
import { renderSetupWizard } from './setup.js';
import { hasTauri, state } from './state.js';
import type { Step } from './backend-types.js';
import type { SettingsRow } from './types.js';

/** Que se passe-t-il quand Windows ouvre la session ? */
export function powerOnMode(gp = state.globalProfile) {
  if (!gp.start_with_windows) return 'off';
  if (!gp.start_in_foreground) return 'tray';
  return gp.start_on_tv ? 'tv' : 'here';
}

export function setPowerOnMode(mode: string, gp = state.globalProfile) {
  gp.start_with_windows = mode !== 'off';
  gp.start_in_foreground = mode === 'here' || mode === 'tv';
  gp.start_on_tv = mode === 'tv';
}

/** Passer sur la télé n'a de sens qu'avec un écran de plus */
export const canOpenOnTv = () =>
  !state.globalProfile.desktop_only && !state.globalProfile.handheld_mode && state.hardware.displays.length > 1;

/** Ce que Windows demande à l'ouverture. Relu au retour de ses fenêtres */
export async function loadSignIn() {
  if (!hasTauri) return;
  const known = JSON.stringify(state.signIn);
  state.signIn = (await invokeBackend('sign_in_state').catch(() => null)) || state.signIn;
  if (JSON.stringify(state.signIn) === known) return;
  if (state.settings.mode === 'global') refreshSettings();
  if (state.setupOpen && state.setupStep === 'signin') renderSetupWizard();
}

export const openSignIn = (step: Step) => invokeBackend('open_sign_in', { step });

/** Au réveil, l'écran verrouillé de Windows ne répond pas à la manette : seul Windows peut ne plus le montrer */
async function setWakePassword(enabled: boolean) {
  setBusy(t('admin.waiting'));
  try {
    await invokeBackend('set_asks_on_waking', { enabled });
  } catch (err) {
    showToast(String(err), true);
  } finally {
    setBusy(null);
  }
  await loadSignIn();
}

function wakePasswordRows(): SettingsRow[] {
  const asks = state.signIn.asks_on_waking;
  if (asks == null) return [];
  return [
    {
      id: 'wake_password',
      label: t('settings.wake_password'),
      hint: t('settings.wake_password_hint'),
      value: asks,
      toggle: true,
      run: () => {
        if (!asks) return setWakePassword(true);
        openConfirmModal({
          title: t('settings.wake_password_title'),
          message: t('settings.wake_password_message'),
          confirmLabel: t('settings.wake_password_confirm'),
          onConfirm: () => setWakePassword(false)
        });
      }
    }
  ];
}

export function getPowerOnRows(openGuide: () => unknown): SettingsRow[] {
  const mode = powerOnMode();
  return [
    {
      id: 'power_on',
      label: t('settings.power_on'),
      hint: t('settings.power_on_hint'),
      value: mode,
      options: [
        { value: 'off', label: t('settings.power_on.off') },
        { value: 'tray', label: t('settings.power_on.tray'), sub: t('settings.power_on.tray_sub') },
        { value: 'here', label: t('settings.power_on.here') },
        ...(canOpenOnTv() || mode === 'tv' ? [{ value: 'tv', label: t('settings.power_on.tv'), sub: t('settings.power_on.tv_sub') }] : [])
      ],
      set: (value) => setPowerOnMode(value)
    },
    // Vesper s'ouvre déjà sans attendre, sauf si Windows a refusé sa tâche
    ...(state.signIn.queued || state.signIn.at_once
      ? [
          {
            id: 'at_once',
            label: t('settings.at_once'),
            hint: t('settings.at_once_hint'),
            value: state.signIn.at_once,
            toggle: true,
            run: async () => {
              await invokeBackend('set_opens_at_once', { enabled: !state.signIn.at_once });
              await loadSignIn();
            }
          }
        ]
      : []),
    {
      id: 'sign_in',
      label: t('setup.signin.heading'),
      hint: t('settings.sign_in_hint'),
      text: state.signIn.automatic ? t('setup.signin.done') : '',
      run: openGuide
    },
    ...wakePasswordRows()
  ];
}
