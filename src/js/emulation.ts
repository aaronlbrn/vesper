/* Réglages des émulateurs */
import { invokeBackend } from './backend.js';
import { showToast } from './feedback.js';
import { t, tCount } from './i18n.js';
import { applyLibrarySettingsUpdate } from './library.js';
import { refreshSettings, renderSettings } from './settings.js';
import { state } from './state.js';
import type { EmulationSettings, PersistedState, FoundEmulator } from './backend-types.js';
import type { SettingsRow } from './types.js';

export async function saveEmulation(change: (settings: EmulationSettings) => void) {
  const { emulation } = state;
  const settings = JSON.parse(JSON.stringify(emulation.settings));
  change(settings);
  const update = await invokeBackend('save_emulation', { settings });
  applyLibrarySettingsUpdate(update);
  if (state.settings.mode) renderSettings();
}

async function searchEmulation() {
  const { emulation } = state;
  if (emulation.searching) return;
  emulation.searching = true;
  refreshSettings();
  try {
    const update = await invokeBackend('emulation_search');
    applyLibrarySettingsUpdate(update);
    const { emulators, folders } = emulation.found;
    showToast(
      t('emu.found_toast', {
        emulators: tCount(emulators.length, 'emu.emulator_one', 'emu.emulator_many'),
        folders: tCount(folders.length, 'emu.folder_one', 'emu.folder_many')
      })
    );
  } catch (err) {
    showToast(String(err), true);
  } finally {
    emulation.searching = false;
    if (state.settings.mode === 'global') refreshSettings();
  }
}

export function getEmulationRows(): SettingsRow[] {
  const { settings, found, systems, searching } = state.emulation;
  const nameOf = (id: string) => (systems.find((s) => s.id === id) || { name: id }).name;
  const same = (a: string, b: string) => a.toLowerCase() === b.toLowerCase();
  const rows: SettingsRow[] = [
    {
      label: searching ? t('emu.searching') : t('emu.search'),
      hint: t('emu.search_hint'),
      run: searchEmulation
    }
  ];
  systems.forEach(({ id, name }) => {
    const chosen = settings.emulators[id] || '';
    const choices = found.emulators.filter((e) => e.systems.includes(id));
    if (chosen && !choices.some((e) => same(e.path, chosen))) {
      choices.push({ name: chosen.split('\\').pop()!, path: chosen } as FoundEmulator);
    }
    const count = state.stores.find((s) => s.id === `emu-${id}`);
    const inFolders = found.folders.some((f) => f.systems.includes(id));
    if (!choices.length && !inFolders) return;
    rows.push({
      label: name,
      hint: !choices.length
        ? t('emu.no_emulator_found')
        : count && count.count
          ? tCount(count.count, 'collections.game_count_one', 'collections.game_count_many')
          : t('emu.no_games_yet'),
      value: chosen,
      options: [
        ...choices.map((e) => ({ value: e.path, label: e.name, sub: e.path })),
        { value: '', label: t('settings.none'), sub: t('emu.hide_system_games') }
      ],
      choose: (path: string) =>
        saveEmulation((s) => {
          // Vide : un choix, que la prochaine recherche respecte
          s.emulators[id] = path;
        })
    });
  });
  const folders = found.folders.slice();
  settings.folders.forEach((path) => {
    if (!folders.some((f) => same(f.path, path))) folders.unshift({ path, count: 0, systems: [] });
  });
  folders.forEach((folder) => {
    const on = settings.folders.some((path) => same(path, folder.path));
    rows.push({
      label: folder.path,
      hint: folder.count
        ? `${tCount(folder.count, 'emu.file_one', 'emu.file_many')}, ${folder.systems.map(nameOf).join(', ')}`
        : t('emu.manual_folder'),
      toggle: true,
      value: on,
      run: () =>
        saveEmulation((s) => {
          s.folders = s.folders.filter((path) => !same(path, folder.path));
          if (!on) s.folders.push(folder.path);
        })
    });
  });
  rows.push(
    {
      label: t('emu.add_folder'),
      run: async () => {
        const path = await invokeBackend('pick_watched_folder');
        if (path) await saveEmulation((s) => s.folders.push(path));
      }
    },
    {
      label: t('emu.add_emulator'),
      run: async () => {
        const emulator = await invokeBackend('pick_emulator');
        if (!emulator) return;
        await saveEmulation((s) => {
          emulator.systems.forEach((id) => {
            s.emulators[id] = emulator.path;
          });
        });
        showToast(`${emulator.name} : ${emulator.systems.map(nameOf).join(', ')}.`);
      }
    }
  );
  return rows;
}

export function applyEmulation(settings: PersistedState) {
  if (settings.emulation) state.emulation.settings = settings.emulation;
  if (settings.emulation_found) state.emulation.found = settings.emulation_found;
}
