/* Exporter et importer les réglages (transfer.rs), pour changer de PC sans tout refaire */
import { invokeBackend } from './backend.js';
import { openConfirmModal } from './confirm.js';
import { showToast } from './feedback.js';
import { getIntlLocale, t } from './i18n.js';
import { askInSettings } from './settings.js';
import { state } from './state.js';
import type { Brought } from './backend-types.js';
import type { SettingsInput } from './types.js';

// Ce que la page garde elle-même. Le reste ne vaut que pour ce PC ou pour la soirée
const PAGE_KEYS = ['vesper.prefs', 'vesper.library.sort', 'vesper.music.lyrics', 'vesper.planets'];
const IMPORTED_KEY = 'vesper.imported';

const readPage = () =>
  Object.fromEntries(PAGE_KEYS.map((key) => [key, localStorage.getItem(key)]).filter(([, value]) => value != null));

function writePage(page: Record<string, string>) {
  for (const key of PAGE_KEYS) if (typeof page[key] === 'string') localStorage.setItem(key, page[key]);
}

const hasKeys = () =>
  Boolean(state.globalProfile.steamgriddb_api_key || state.retroAccount.api_key || state.xboxAccount.api_key || state.igdb.client_secret);

function today() {
  const now = new Date();
  return [now.getFullYear(), now.getMonth() + 1, now.getDate()].map((n) => String(n).padStart(2, '0')).join('-');
}

async function exportSettings(password: string) {
  const isSaved = await invokeBackend('export_settings', { page: readPage(), password, day: today() });
  if (isSaved) showToast(t('transfer.exported'), false, { kind: 'success' });
}

/** Mot de passe refusé : le dire, et le demander encore */
function askPassword(input: Partial<SettingsInput>, run: (password: string) => unknown) {
  askInSettings({
    label: t('transfer.password'),
    input: {
      current: '',
      maxLength: 128,
      ...input,
      save: async (password: string) => {
        try {
          await run(password);
        } catch (err) {
          showToast(String(err), true);
          if (state.settings.mode) askPassword(input, run);
        }
      }
    }
  });
}

/** Le mot de passe se choisit en clair : une faute de frappe rendrait les clés illisibles */
export function askExport() {
  if (!hasKeys()) return exportSettings('');
  askPassword({ note: t('transfer.export_note'), action: t('transfer.export_confirm') }, exportSettings);
}

async function importSettings(password: string, programs: boolean) {
  showToast(t('transfer.importing'));
  const page = await invokeBackend('import_settings', { password, page: readPage(), programs });
  writePage(page || {});
  sessionStorage.setItem(IMPORTED_KEY, '1');
  window.location.reload();
}

/** Un fichier peut venir de n'importe qui : ce qu'il ferait ouvrir à Vesper se montre en entier, et se refuse d'un appui */
function askPrograms(programs: Brought[], next: (programs: boolean) => unknown) {
  if (!programs.length) return next(false);
  openConfirmModal({
    title: t('transfer.programs'),
    items: programs.map(({ title, path }) => [title, path].filter(Boolean).join(' — ')),
    message: t('transfer.programs_text'),
    cancelLabel: t('transfer.programs_leave'),
    confirmLabel: t('transfer.programs_take'),
    onCancel: () => next(false),
    onConfirm: () => next(true)
  });
}

export async function askImport() {
  const file = await invokeBackend('pick_settings_file');
  if (!file) return;
  const date = new Date(file.exported_at * 1000).toLocaleDateString(getIntlLocale(), { dateStyle: 'long' });
  openConfirmModal({
    title: t('transfer.import'),
    message: t('transfer.import_text', { date }),
    confirmLabel: t('transfer.import_confirm'),
    onConfirm: () =>
      askPrograms(file.programs, async (programs) => {
        const run = (password: string) => importSettings(password, programs);
        if (file.has_keys) {
          askPassword({ secret: true, note: t('transfer.import_note'), action: t('transfer.import_confirm') }, run);
          return;
        }
        try {
          await run('');
        } catch (err) {
          showToast(String(err), true);
        }
      })
  });
}

/** Après le rechargement qui suit un import */
export function announceImport() {
  if (!sessionStorage.getItem(IMPORTED_KEY)) return;
  sessionStorage.removeItem(IMPORTED_KEY);
  showToast(t('transfer.imported'), false, { kind: 'success' });
}
