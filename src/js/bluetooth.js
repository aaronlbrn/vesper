/* Bluetooth dans le Centre de contrôle : casques, enceintes et manettes sans ouvrir Windows */
import { invokeBackend } from './backend.js';
import { showToast } from './feedback.js';
import { loadSound } from './sound.js';
import { hasTauri, state } from './state.js';

const BT_ICONS = {
  audio:
    '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.85" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M4 13a8 8 0 0 1 16 0"/><rect x="3" y="13" width="4" height="6.5" rx="1.6"/><rect x="17" y="13" width="4" height="6.5" rx="1.6"/></svg>',
  gamepad:
    '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M6.5 7.5h11a4 4 0 0 1 3.9 4.8l-.9 4.2a2.5 2.5 0 0 1-4.3 1.1L14.5 16h-5l-1.7 1.6a2.5 2.5 0 0 1-4.3-1.1l-.9-4.2A4 4 0 0 1 6.5 7.5z"/><path d="M8.5 10.5v3M7 12h3M15.5 11.2h.01M17.2 12.8h.01"/></svg>',
  other:
    '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.85" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="m7 7 10 10-5 4V3l5 4L7 17"/></svg>',
  scan:
    '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><circle cx="11" cy="11" r="7"/><path d="m20 20-3.5-3.5"/></svg>',
  refresh:
    '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M20 11a8 8 0 1 0 2 5.3"/><path d="M20 4v7h-7"/></svg>'
};

const KIND_LABELS = {
  audio: 'Audio',
  gamepad: 'Manette',
  other: 'Appareil'
};

function ensureBtState() {
  if (!state.bluetooth) {
    state.bluetooth = {
      loaded: false,
      available: true,
      loading: false,
      scanning: false,
      busyAddress: null,
      devices: [],
      nearby: []
    };
  }
  return state.bluetooth;
}

export async function loadBluetooth(render) {
  const bt = ensureBtState();
  if (!hasTauri) {
    bt.loaded = true;
    bt.available = true;
    bt.devices = [
      { address: 'AA:BB:CC:11:22:33', name: 'Sony WH-1000XM5', kind: 'audio', connected: true, paired: true },
      { address: 'AA:BB:CC:44:55:66', name: 'AirPods Pro', kind: 'audio', connected: false, paired: true },
      { address: 'D4:2F:4B:9C:FC:61', name: 'DualSense Wireless Controller', kind: 'gamepad', connected: true, paired: true }
    ];
    if (render) render();
    return;
  }
  if (bt.loading) return;
  bt.loading = true;
  if (render) render();
  try {
    const snap = await invokeBackend('bluetooth_list');
    bt.available = Boolean(snap && snap.available);
    bt.devices = Array.isArray(snap && snap.devices) ? snap.devices : [];
    bt.loaded = true;
  } catch (err) {
    showToast(String(err), true);
  } finally {
    bt.loading = false;
    if (render) render();
  }
}

export async function scanBluetooth(render) {
  const bt = ensureBtState();
  if (bt.scanning) return;
  bt.scanning = true;
  if (render) render();
  if (!hasTauri) {
    bt.scanning = false;
    bt.nearby = [{ address: '11:22:33:44:55:77', name: 'Casque en mode appairage', kind: 'audio', connected: false, paired: false }];
    if (render) render();
    return;
  }
  try {
    const snap = await invokeBackend('bluetooth_scan');
    bt.available = Boolean(snap && snap.available);
    bt.nearby = Array.isArray(snap && snap.devices) ? snap.devices : [];
    if (!bt.nearby.length) {
      showToast('Aucun nouvel appareil détecté. Mettez le casque ou la manette en mode appairage.');
    }
  } catch (err) {
    showToast(String(err), true);
  } finally {
    bt.scanning = false;
    if (render) render();
  }
}

async function toggleDeviceConnection(dev, render) {
  const bt = ensureBtState();
  if (bt.busyAddress) return;
  bt.busyAddress = dev.address;
  if (render) render();
  try {
    if (!hasTauri) {
      dev.connected = !dev.connected;
      showToast(dev.connected ? `${dev.name} connecté.` : `${dev.name} déconnecté.`);
      return;
    }
    const msg = dev.connected
      ? await invokeBackend('bluetooth_disconnect', { address: dev.address })
      : await invokeBackend('bluetooth_connect', { address: dev.address, kind: dev.kind });
    showToast(`${dev.name} : ${msg}`);
    // Laisse Windows stabiliser le lien avant de relire l'état et les sorties audio
    setTimeout(() => {
      loadBluetooth(render);
      if (dev.kind === 'audio') loadSound();
    }, 1200);
  } catch (err) {
    showToast(String(err), true);
  } finally {
    bt.busyAddress = null;
    if (render) render();
  }
}

async function pairNearbyDevice(dev, render) {
  const bt = ensureBtState();
  if (bt.busyAddress) return;
  bt.busyAddress = dev.address;
  if (render) render();
  try {
    if (!hasTauri) {
      bt.nearby = bt.nearby.filter((d) => d.address !== dev.address);
      bt.devices.unshift({ ...dev, paired: true, connected: true });
      showToast(`${dev.name} appairé et connecté.`);
      return;
    }
    const msg = await invokeBackend('bluetooth_pair', { address: dev.address });
    showToast(`${dev.name} : ${msg}`);
    bt.nearby = bt.nearby.filter((d) => d.address !== dev.address);
    setTimeout(() => {
      loadBluetooth(render);
      if (dev.kind === 'audio') loadSound();
    }, 1200);
  } catch (err) {
    showToast(String(err), true);
  } finally {
    bt.busyAddress = null;
    if (render) render();
  }
}

export function bluetoothSummary() {
  const bt = ensureBtState();
  if (!bt.loaded) return 'Casques et manettes';
  if (!bt.available) return 'Indisponible';
  const connected = bt.devices.filter((d) => d.connected);
  if (connected.length === 1) return connected[0].name;
  if (connected.length > 1) return `${connected.length} connectés`;
  return bt.devices.length ? `${bt.devices.length} appairé${bt.devices.length > 1 ? 's' : ''}` : 'Aucun appareil';
}

export function getBluetoothItems(render) {
  const bt = ensureBtState();
  if (bt.loading && !bt.loaded) {
    return [{ label: 'Chargement Bluetooth…', sub: 'Lecture des appareils Windows', keepOpen: true, run: () => {} }];
  }
  if (!bt.available) {
    return [
      {
        label: 'Bluetooth inactif ou absent',
        sub: 'Activez l’adaptateur Bluetooth de ce PC',
        icon: BT_ICONS.other,
        keepOpen: true,
        run: () => loadBluetooth(render)
      }
    ];
  }

  const items = [];
  for (const dev of bt.devices) {
    const busy = bt.busyAddress === dev.address;
    const kindLabel = KIND_LABELS[dev.kind] || 'Appareil';
    items.push({
      label: dev.name,
      sub: busy
        ? dev.connected
          ? 'Déconnexion…'
          : 'Connexion…'
        : dev.connected
          ? `Connecté · ${kindLabel}`
          : `Appairé · ${kindLabel}`,
      icon: BT_ICONS[dev.kind] || BT_ICONS.other,
      confirmLabel: dev.connected ? 'Déconnecter' : 'Connecter',
      keepOpen: true,
      run: () => toggleDeviceConnection(dev, render)
    });
  }

  items.push({
    label: bt.scanning ? 'Recherche en cours…' : 'Appairer un nouvel appareil',
    sub: bt.scanning ? 'Mettez votre casque ou manette en mode appairage' : 'Rechercher un casque ou une manette à proximité',
    icon: BT_ICONS.scan,
    confirmLabel: 'Rechercher',
    keepOpen: true,
    run: () => scanBluetooth(render)
  });

  for (const dev of bt.nearby) {
    const busy = bt.busyAddress === dev.address;
    items.push({
      label: dev.name,
      sub: busy ? 'Appairage en cours…' : `Nouveau · ${KIND_LABELS[dev.kind] || 'Appareil'}`,
      icon: BT_ICONS[dev.kind] || BT_ICONS.other,
      confirmLabel: 'Appairer',
      keepOpen: true,
      run: () => pairNearbyDevice(dev, render)
    });
  }

  items.push({
    label: 'Actualiser la liste',
    sub: `${bt.devices.length} appareil${bt.devices.length > 1 ? 's' : ''} enregistré${bt.devices.length > 1 ? 's' : ''}`,
    icon: BT_ICONS.refresh,
    keepOpen: true,
    run: () => loadBluetooth(render)
  });

  return items;
}
