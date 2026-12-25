/* Ce que Tauri et les trois scripts chargés avant la page posent sur `window` */
import type { BackendEvents, Commands } from './backend-types.js';
import type { ButtonStyle, KeyboardOptions, KeyLabels, PadBrand, SoundHow } from './types.js';

type CommandArgs<K extends keyof Commands> = Commands[K]['args'] extends undefined ? [] : [args: Commands[K]['args']];

interface TauriEvent<T> {
  payload: T;
}

interface Tauri {
  core: {
    invoke<K extends keyof Commands>(cmd: K, ...args: CommandArgs<K>): Promise<Commands[K]['result']>;
  };
  window?: {
    getCurrentWindow(): {
      isFullscreen(): Promise<boolean>;
      setFullscreen(on: boolean): Promise<void>;
      isVisible(): Promise<boolean>;
      isMinimized(): Promise<boolean>;
    };
  };
  event: {
    listen<K extends keyof BackendEvents>(name: K, run: (event: TauriEvent<BackendEvents[K]>) => void): Promise<() => void>;
  };
}

declare global {
  interface Window {
    /** Absent dans un simple navigateur */
    __TAURI__?: Tauri;
    /** Goûts gardés dans settings.json, voir page-store.ts */
    __VESPER_PAGE__?: Record<string, string>;
    VesperGlyphs: {
      swapped: boolean;
      keyLabelFor(btn: string | null, el: Element | null): string | null;
      render(family: string, btn: string | null, onLight?: boolean, colored?: boolean): string;
      applyAll(mode: ButtonStyle, brand: PadBrand | null, usingPad: boolean, labels?: KeyLabels | null): void;
    };
    VesperKeyboard: {
      open(options?: KeyboardOptions): void;
      close(options?: { silent?: boolean }): void;
      isOpen(): boolean;
      handle(action: string): boolean;
      lastSound: string | null;
    };
    VesperSounds: {
      names: string[];
      pack: string;
      volume: number;
      makeRoom(ctx: BaseAudioContext, seconds: number): AudioNode;
      play(name: string, how?: SoundHow): void;
      warm(): void;
      hush(): void;
      render(name: string, seconds?: number, pack?: string): Promise<AudioBuffer>;
    };
  }
}

export type { CommandArgs, Tauri };
