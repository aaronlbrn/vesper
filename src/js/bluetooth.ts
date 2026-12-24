/* Bluetooth dans le Centre de contrôle : casques, enceintes et manettes sans ouvrir Windows */
import { invokeBackend } from './backend.js';
import { showToast } from './feedback.js';
import { t, tCount } from './i18n.js';
import { loadSound } from './sound.js';
import { hasTauri, state } from './state.js';
import type { BluetoothDeviceItem } from './backend-types.js';
import type { QuickItem } from './types.js';

const BT_ICONS: Record<string, string> = {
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

const KIND_LABEL_KEYS: Record<string, string> = {
  audio: 'bt.kind.audio',
  gamepad: 'quick.pad',
  other: 'bt.kind.other'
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

export async function loadBluetooth(render: () => unknown) {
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
    bt.devices = Array.isArray(snap && snap.devices) ? snap!.devices : [];
    bt.loaded = true;
  } catch (err) {
    showToast(String(err), true);
  } finally {
    bt.loading = false;
    if (render) render();
  }
}

export async function scanBluetooth(render: () => unknown) {
  const bt = ensureBtState();
  if (bt.scanning) return;
  bt.scanning = true;
  if (render) render();
  if (!hasTauri) {
    bt.scanning = false;
    bt.nearby = [{ address: '11:22:33:44:55:77', name: t('bt.demo_pairing_headset'), kind: 'audio', connected: false, paired: false }];
    if (render) render();
    return;
  }
  try {
    const snap = await invokeBackend('bluetooth_scan');
    bt.available = Boolean(snap && snap.available);
    bt.nearby = Array.isArray(snap && snap.devices) ? snap!.devices : [];
    if (!bt.nearby.length) {
      showToast(t('bt.no_new_device'));
    }
  } catch (err) {
    showToast(String(err), true);
  } finally {
    bt.scanning = false;
    if (render) render();
  }
}

const iconOf = (dev: BluetoothDeviceItem) => ({ kind: dev.kind === 'audio' ? 'audio' : 'pad' });

async function toggleDeviceConnection(dev: BluetoothDeviceItem, render: () => unknown) {
  const bt = ensureBtState();
  if (bt.busyAddress) return;
  bt.busyAddress = dev.address;
  if (render) render();
  try {
    if (!hasTauri) {
      dev.connected = !dev.connected;
      showToast(dev.connected ? t('bt.connected_toast', { name: dev.name }) : t('bt.disconnected_toast', { name: dev.name }), false, iconOf(dev));
      return;
    }
    const msg = dev.connected
      ? await invokeBackend('bluetooth_disconnect', { address: dev.address })
      : await invokeBackend('bluetooth_connect', { address: dev.address, kind: dev.kind });
    showToast(`${dev.name} : ${msg}`, false, iconOf(dev));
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

async function pairNearbyDevice(dev: BluetoothDeviceItem, render: () => unknown) {
  const bt = ensureBtState();
  if (bt.busyAddress) return;
  bt.busyAddress = dev.address;
  if (render) render();
  try {
    if (!hasTauri) {
      bt.nearby = bt.nearby.filter((d) => d.address !== dev.address);
      bt.devices.unshift({ ...dev, paired: true, connected: true });
      showToast(t('bt.paired_toast', { name: dev.name }), false, iconOf(dev));
      return;
    }
    const msg = await invokeBackend('bluetooth_pair', { address: dev.address });
    showToast(`${dev.name} : ${msg}`, false, iconOf(dev));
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
  if (!bt.loaded) return t('bt.summary_default');
  if (!bt.available) return t('sound.unavailable');
  const connected = bt.devices.filter((d) => d.connected);
  if (connected.length === 1) return connected[0].name;
  if (connected.length > 1) return t('bt.connected_count', { count: connected.length });
  return bt.devices.length
    ? tCount(bt.devices.length, 'bt.paired_one', 'bt.paired_many')
    : t('bt.no_device');
}

export function getBluetoothItems(render: () => unknown): QuickItem[] {
  const bt = ensureBtState();
  if (bt.loading && !bt.loaded) {
    return [{ label: t('bt.loading'), sub: t('bt.loading_sub'), keepOpen: true, run: () => {} }];
  }
  if (!bt.available) {
    return [
      {
        label: t('bt.unavailable'),
        sub: t('bt.unavailable_sub'),
        icon: BT_ICONS.other,
        keepOpen: true,
        run: () => loadBluetooth(render)
      }
    ];
  }

  const items = [];
  for (const dev of bt.devices) {
    const busy = bt.busyAddress === dev.address;
    const kindLabel = t(KIND_LABEL_KEYS[dev.kind] || 'bt.kind.other');
    items.push({
      label: dev.name,
      sub: busy
        ? dev.connected
          ? t('bt.disconnecting')
          : t('bt.connecting')
        : dev.connected
          ? t('bt.status_connected', { kind: kindLabel })
          : t('bt.status_paired', { kind: kindLabel }),
      icon: BT_ICONS[dev.kind] || BT_ICONS.other,
      confirmLabel: dev.connected ? t('bt.disconnect') : t('bt.connect'),
      keepOpen: true,
      run: () => toggleDeviceConnection(dev, render)
    });
  }

  items.push({
    label: bt.scanning ? t('bt.scanning') : t('bt.pair_new'),
    sub: bt.scanning ? t('bt.scanning_sub') : t('bt.pair_new_sub'),
    icon: BT_ICONS.scan,
    confirmLabel: t('header.search'),
    keepOpen: true,
    run: () => scanBluetooth(render)
  });

  for (const dev of bt.nearby) {
    const busy = bt.busyAddress === dev.address;
    items.push({
      label: dev.name,
      sub: busy ? t('bt.pairing') : t('bt.status_new', { kind: t(KIND_LABEL_KEYS[dev.kind] || 'bt.kind.other') }),
      icon: BT_ICONS[dev.kind] || BT_ICONS.other,
      confirmLabel: t('bt.pair'),
      keepOpen: true,
      run: () => pairNearbyDevice(dev, render)
    });
  }

  items.push({
    label: t('bt.refresh'),
    sub: tCount(bt.devices.length, 'bt.saved_one', 'bt.saved_many'),
    icon: BT_ICONS.refresh,
    keepOpen: true,
    run: () => loadBluetooth(render)
  });

  return items;
}
