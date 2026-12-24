/* Appels à Vesper (Rust) et journal des erreurs */
import type { Commands } from './backend-types.js';
import type { CommandArgs } from './globals.js';
import { hasTauri } from './state.js';

// Dans le journal de Vesper, pour comprendre après coup
export function logError(message: unknown) {
  if (hasTauri) window.__TAURI__!.core.invoke('log_frontend_error', { message: String(message) }).catch(() => {});
}

export type CommandWithoutArgs = { [K in keyof Commands]: Commands[K]['args'] extends undefined ? K : never }[keyof Commands];

/** Sans Tauri (simple navigateur), la réponse est toujours `null` */
export function invokeBackend<K extends keyof Commands>(cmd: K, ...args: CommandArgs<K>): Promise<Commands[K]['result'] | null>;
export function invokeBackend<K extends CommandWithoutArgs>(cmd: K): Promise<Commands[K]['result'] | null>;
export function invokeBackend<K extends keyof Commands>(cmd: K, args: Commands[K]['args']): Promise<Commands[K]['result'] | null>;
export async function invokeBackend(cmd: keyof Commands, args?: Commands[keyof Commands]['args']): Promise<unknown> {
  if (!hasTauri) return null;
  try {
    return await (window.__TAURI__!.core.invoke as (cmd: string, args: unknown) => Promise<unknown>)(cmd, args);
  } catch (err) {
    logError(`${cmd} : ${err}`);
    throw err;
  }
}
