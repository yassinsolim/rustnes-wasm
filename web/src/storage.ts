/** Saves, states and settings in localStorage. */

const PREFIX = "rustnes";
const CHUNK = 0x8000;

export function toBase64(data: Uint8Array): string {
  let text = "";
  for (let i = 0; i < data.length; i += CHUNK) {
    text += String.fromCharCode(...data.subarray(i, i + CHUNK));
  }
  return btoa(text);
}

/** Returns null for text that is not base64. */
export function fromBase64(text: string): Uint8Array | null {
  try {
    return Uint8Array.from(atob(text), (char) => char.charCodeAt(0));
  } catch {
    return null;
  }
}

export type SaveKind = "battery" | "state";

export class Store {
  readonly #backend: Storage;

  constructor(backend: Storage) {
    this.#backend = backend;
  }

  read(kind: SaveKind, cartridge: string): Uint8Array | null {
    const text = this.#backend.getItem(`${PREFIX}:${kind}:${cartridge}`);
    return text === null ? null : fromBase64(text);
  }

  /** Returns false when the browser refuses, usually because storage is full. */
  write(kind: SaveKind, cartridge: string, data: Uint8Array): boolean {
    return this.#set(`${PREFIX}:${kind}:${cartridge}`, toBase64(data));
  }

  readSettings<T extends object>(defaults: T): T {
    try {
      const saved: unknown = JSON.parse(this.#backend.getItem(`${PREFIX}:settings`) ?? "{}");
      const settings = { ...defaults };
      for (const key of Object.keys(defaults) as (keyof T)[]) {
        const value = (saved as Partial<T> | null)?.[key];
        if (typeof value === typeof defaults[key]) settings[key] = value as T[keyof T];
      }
      return settings;
    } catch {
      return { ...defaults };
    }
  }

  writeSettings(settings: object): void {
    this.#set(`${PREFIX}:settings`, JSON.stringify(settings));
  }

  #set(key: string, value: string): boolean {
    try {
      this.#backend.setItem(key, value);
      return true;
    } catch {
      return false;
    }
  }
}
