/* Vesper Pro : achat unique, vérification hors ligne (Ed25519 dans pro.rs). Votre Galaxie reste toujours gratuite */
import { invokeBackend } from './backend.js';
import { showToast } from './feedback.js';
import { t } from './i18n.js';
import { openSettings, openSettingsPage, renderSettings } from './settings.js';
import { hasTauri, state } from './state.js';
import type { SettingsRow } from './types.js';

export const FREE_COLLECTIONS_LIMIT = 2;

export const isPro = () => Boolean(state.pro && state.pro.active);

/** Ouvre la page Vesper Pro dans les Réglages (depuis n’importe quel écran) */
export function openProPage() {
  if (state.settings.mode !== 'global') openSettings('global');
  openSettingsPage('pro');
}

/** Laisse passer si Pro est actif, sinon ouvre la page Vesper Pro */
export function requirePro(): boolean {
  if (isPro()) return true;
  openProPage();
  return false;
}

/** Étiquette discrète « Pro » quand Vesper Pro n’est pas encore activé */
export const proTag = (label: string) => (isPro() ? label : `${label} · Pro`);

export async function activateProKey(rawKey: string) {
  const clean = (rawKey || '').trim();
  if (!clean || !hasTauri) return;
  const status = await invokeBackend('pro_activate', { key: clean });
  if (status) state.pro = status;
  showToast(t('pro.activated'), false, { kind: 'success' });
  if (state.settings.mode) renderSettings();
}

export async function deactivateProKey() {
  if (!hasTauri) return;
  await invokeBackend('pro_deactivate');
  state.pro = { active: false, edition: null, key_hint: null, issued: null };
  showToast(t('pro.deactivated'));
  if (state.settings.mode) renderSettings();
}

export function getProRows(): SettingsRow[] {
  const active = isPro();
  const detail = [state.pro.key_hint, state.pro.issued].filter(Boolean).join(' · ');
  return [
    {
      id: 'pro-status',
      label: t('pro.status'),
      hint: active ? detail || t('pro.status_active_hint') : t('pro.status_free_hint'),
      text: active ? t('pro.active') : t('pro.free')
    },
    {
      id: 'pro-activate',
      label: active ? t('pro.change_key') : t('pro.enter_key'),
      hint: t('pro.enter_key_hint'),
      text: active ? state.pro.key_hint || t('pro.active') : t('pro.activate_btn'),
      input: {
        current: '',
        maxLength: 1024,
        note: t('pro.key_note'),
        save: activateProKey
      }
    },
    ...(active
      ? [
          {
            id: 'pro-deactivate',
            label: t('pro.deactivate'),
            hint: t('pro.deactivate_hint'),
            danger: true,
            run: deactivateProKey
          }
        ]
      : []),
    { id: 'pro-pillar-look', group: t('pro.included'), label: t('pro.pillar.look'), hint: t('pro.pillar.look_hint') },
    { id: 'pro-pillar-profile', label: t('pro.pillar.profile'), hint: t('pro.pillar.profile_hint') },
    { id: 'pro-pillar-clips', label: t('pro.pillar.clips'), hint: t('pro.pillar.clips_hint') },
    { id: 'pro-pillar-power', label: t('pro.pillar.power'), hint: t('pro.pillar.power_hint') }
  ];
}
