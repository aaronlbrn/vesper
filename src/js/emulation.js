/* Réglages des émulateurs */
import { invokeBackend } from './backend.js';
import { showToast } from './feedback.js';
import { plural } from './format.js';
import { applyLibrarySettingsUpdate } from './library.js';
import { refreshSettings, renderSettings } from './settings.js';
import { state } from './state.js';

export async function saveEmulation(change) {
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
    showToast(`${plural(emulators.length, 'émulateur')} et ${plural(folders.length, 'dossier')} de jeux trouvés.`);
  } catch (err) {
    showToast(String(err), true);
  } finally {
    emulation.searching = false;
    if (state.settings.mode === 'global') refreshSettings();
  }
}

export function getEmulationRows() {
  const { settings, found, systems, searching } = state.emulation;
  const nameOf = (id) => (systems.find((s) => s.id === id) || { name: id }).name;
  const same = (a, b) => a.toLowerCase() === b.toLowerCase();
  const rows = [
    {
      label: searching ? 'Recherche en cours…' : 'Chercher mes émulateurs et mes jeux',
      hint: 'Parcourt les disques de ce PC, sans rien modifier',
      run: searchEmulation
    }
  ];
  systems.forEach(({ id, name }) => {
    const chosen = settings.emulators[id] || '';
    const choices = found.emulators.filter((e) => e.systems.includes(id));
    if (chosen && !choices.some((e) => same(e.path, chosen))) {
      choices.push({ name: chosen.split('\\').pop(), path: chosen });
    }
    const count = state.stores.find((s) => s.id === `emu-${id}`);
    const inFolders = found.folders.some((f) => f.systems.includes(id));
    if (!choices.length && !inFolders) return;
    rows.push({
      label: name,
      hint: !choices.length
        ? 'Des jeux sont là, mais aucun émulateur n’a été trouvé'
        : count && count.count
          ? plural(count.count, 'jeu').replace(/jeus$/, 'jeux')
          : 'Aucun jeu pour le moment',
      value: chosen,
      options: [
        ...choices.map((e) => ({ value: e.path, label: e.name, sub: e.path })),
        { value: '', label: 'Aucun', sub: 'Ne pas afficher ces jeux' }
      ],
      choose: (path) =>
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
        ? `${plural(folder.count, 'fichier')}, ${folder.systems.map(nameOf).join(', ')}`
        : 'Dossier ajouté à la main',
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
      label: 'Ajouter un dossier de jeux…',
      run: async () => {
        const path = await invokeBackend('pick_watched_folder');
        if (path) await saveEmulation((s) => s.folders.push(path));
      }
    },
    {
      label: 'Ajouter un émulateur…',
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

export function applyEmulation(settings) {
  if (settings.emulation) state.emulation.settings = settings.emulation;
  if (settings.emulation_found) state.emulation.found = settings.emulation_found;
}
