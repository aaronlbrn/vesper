/* Appels à Vesper (Rust) et journal des erreurs */
import { hasTauri } from './state.js';

// Dans le journal de Vesper, pour comprendre après coup
export function logError(message) {
  if (hasTauri) window.__TAURI__.core.invoke('log_frontend_error', { message: String(message) }).catch(() => {});
}

export async function invokeBackend(cmd, args) {
  if (!hasTauri) return null;
  try {
    return await window.__TAURI__.core.invoke(cmd, args);
  } catch (err) {
    logError(`${cmd} : ${err}`);
    throw err;
  }
}
