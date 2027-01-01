import { describe, expect, it } from "vitest";
import { Store, fromBase64, toBase64 } from "../src/storage.ts";

class MemoryStorage implements Storage {
  readonly #items = new Map<string, string>();
  full = false;
  get length() {
    return this.#items.size;
  }
  clear() {
    this.#items.clear();
  }
  getItem(key: string) {
    return this.#items.get(key) ?? null;
  }
  key(index: number) {
    return [...this.#items.keys()][index] ?? null;
  }
  removeItem(key: string) {
    this.#items.delete(key);
  }
  setItem(key: string, value: string) {
    if (this.full) throw new DOMException("full", "QuotaExceededError");
    this.#items.set(key, value);
  }
}

describe("base64", () => {
  it("round-trips more bytes than one call can take as arguments", () => {
    const data = Uint8Array.from({ length: 200_001 }, (_, i) => (i * 31) & 0xff);
    expect(fromBase64(toBase64(data))).toEqual(data);
  });

  it("rejects text that is not base64", () => {
    expect(fromBase64("%%%")).toBeNull();
  });
});

describe("Store", () => {
  it("keeps kinds and cartridges apart", () => {
    const store = new Store(new MemoryStorage());
    store.write("state", "a", Uint8Array.of(1));
    store.write("battery", "a", Uint8Array.of(2));
    expect(store.read("state", "a")).toEqual(Uint8Array.of(1));
    expect(store.read("battery", "a")).toEqual(Uint8Array.of(2));
    expect(store.read("state", "b")).toBeNull();
  });

  it("reports a full storage and keeps the previous save", () => {
    const backend = new MemoryStorage();
    const store = new Store(backend);
    store.write("state", "a", Uint8Array.of(1));
    backend.full = true;
    expect(store.write("state", "a", Uint8Array.of(9))).toBe(false);
    expect(store.read("state", "a")).toEqual(Uint8Array.of(1));
  });

  it("falls back to defaults for damaged or mistyped settings", () => {
    const backend = new MemoryStorage();
    const store = new Store(backend);
    const defaults = { display: "crt", volume: 70 };
    for (const text of ["{oops", "null", '{"volume":"loud","extra":1}']) {
      backend.setItem("rustnes:settings", text);
      expect(store.readSettings(defaults)).toEqual(defaults);
    }
    store.writeSettings({ display: "crisp", volume: 0 });
    expect(store.readSettings(defaults)).toEqual({ display: "crisp", volume: 0 });
  });
});
