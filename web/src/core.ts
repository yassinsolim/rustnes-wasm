/** Typed wrapper around the WebAssembly exports of `crates/rustnes-wasm`. */

interface Exports {
  memory: WebAssembly.Memory;
  input_buffer(length: number): number;
  output_ptr(): number;
  homebrew_rom(index: number): number;
  load_rom(): number;
  cartridge_info(): number;
  run_frame(): number;
  rewind_frame(): number;
  rewind_len(): number;
  step(): number;
  reset(): void;
  set_buttons(mask: number): void;
  render_screen(): number;
  render_pattern_tables(palette: number): number;
  render_name_tables(): number;
  audio_len(): number;
  audio_ptr(): number;
  clear_audio(): void;
  save_state(): number;
  load_state(): number;
  export_battery(): number;
  import_battery(): number;
  inspect(): number;
}

interface Size {
  readonly width: number;
  readonly height: number;
}

export const SCREEN: Size = { width: 256, height: 240 };
export const PATTERNS: Size = { width: 256, height: 128 };
export const NAMETABLES: Size = { width: 512, height: 480 };
/** CPU clock over cycles per frame; every other frame is a dot shorter. */
export const FRAME_RATE = 1_789_773 / 29_780.5;
export const SAMPLE_RATE = 44_100;

export interface CartridgeInfo {
  mapper: number;
  board: string;
  prgSize: number;
  /** 0 when the cartridge has character RAM. */
  chrSize: number;
  battery: boolean;
  /** Identifies the ROM for saves. */
  id: string;
}

export interface Instruction {
  address: number;
  bytes: number[];
  text: string;
}

/** The four bytes of an OAM entry. */
export type SpriteBytes = [y: number, tile: number, attributes: number, x: number];

export interface Inspection {
  a: number;
  x: number;
  y: number;
  sp: number;
  pc: number;
  p: number;
  jammed: boolean;
  cycles: number;
  scanline: number;
  dot: number;
  ctrl: number;
  mask: number;
  status: number;
  mirroring: string;
  tallSprites: boolean;
  /** Pulse 1, pulse 2, triangle and noise from 0 to 15, DMC from 0 to 127. */
  levels: [number, number, number, number, number];
  /** 8 KiB program banks at $8000, $A000, $C000 and $E000. */
  banks: [number, number, number, number];
  code: Instruction[];
  palette: { index: number; rgb: string }[];
  sprites: SpriteBytes[];
}

export class Emulator {
  readonly #wasm: Exports;
  readonly #decoder = new TextDecoder();

  constructor(instance: WebAssembly.Instance) {
    this.#wasm = instance.exports as unknown as Exports;
  }

  static async load(url: string): Promise<Emulator> {
    const { instance } = await WebAssembly.instantiateStreaming(fetch(url));
    return new Emulator(instance);
  }

  homebrew(index: number): Uint8Array {
    return this.#output(this.#wasm.homebrew_rom(index));
  }

  /** Throws with a readable message and keeps the old cartridge on failure. */
  loadRom(rom: Uint8Array): CartridgeInfo {
    this.#send(rom);
    this.#check(this.#wasm.load_rom());
    return this.#json<CartridgeInfo>(this.#wasm.cartridge_info());
  }

  runFrame(): number {
    return this.#wasm.run_frame();
  }

  /** Goes back one frame; false at the start of the recording. */
  rewindFrame(): boolean {
    return this.#wasm.rewind_frame() !== 0;
  }

  /** Frames that can be rewound. */
  get rewindLength(): number {
    return this.#wasm.rewind_len();
  }

  step(): number {
    return this.#wasm.step();
  }

  reset(): void {
    this.#wasm.reset();
  }

  setButtons(mask: number): void {
    this.#wasm.set_buttons(mask);
  }

  /** RGBA view into WebAssembly memory; valid until the next call. */
  screen(): Uint8Array<ArrayBuffer> {
    return this.#picture(this.#wasm.render_screen(), SCREEN);
  }

  /** RGBA view into WebAssembly memory; valid until the next call. */
  patterns(palette: number): Uint8Array<ArrayBuffer> {
    return this.#picture(this.#wasm.render_pattern_tables(palette), PATTERNS);
  }

  /** RGBA view into WebAssembly memory; valid until the next call. */
  nametables(): Uint8Array<ArrayBuffer> {
    return this.#picture(this.#wasm.render_name_tables(), NAMETABLES);
  }

  /** Removes and returns the buffered mono samples. */
  takeAudio(): Float32Array<ArrayBuffer> {
    const length = this.#wasm.audio_len();
    const pointer = this.#wasm.audio_ptr();
    const samples = new Float32Array(this.#wasm.memory.buffer as ArrayBuffer, pointer, length).slice();
    this.#wasm.clear_audio();
    return samples;
  }

  dropAudio(): void {
    this.#wasm.clear_audio();
  }

  saveState(): Uint8Array {
    return this.#output(this.#wasm.save_state());
  }

  /** Throws with a readable message and changes nothing on failure. */
  loadState(state: Uint8Array): void {
    this.#send(state);
    this.#check(this.#wasm.load_state());
  }

  /** Battery-backed RAM, or null when the cartridge has none. */
  exportBattery(): Uint8Array | null {
    const length = this.#wasm.export_battery();
    return length > 0 ? this.#output(length) : null;
  }

  importBattery(save: Uint8Array): boolean {
    this.#send(save);
    return this.#wasm.import_battery() !== 0;
  }

  inspect(): Inspection {
    return this.#json<Inspection>(this.#wasm.inspect());
  }

  #view(pointer: number, length: number): Uint8Array<ArrayBuffer> {
    return new Uint8Array(this.#wasm.memory.buffer as ArrayBuffer, pointer, length);
  }

  #picture(pointer: number, size: Size): Uint8Array<ArrayBuffer> {
    return this.#view(pointer, size.width * size.height * 4);
  }

  #send(data: Uint8Array): void {
    const pointer = this.#wasm.input_buffer(data.length);
    this.#view(pointer, data.length).set(data);
  }

  #output(length: number): Uint8Array {
    return this.#view(this.#wasm.output_ptr(), length).slice();
  }

  #check(errorLength: number): void {
    if (errorLength > 0) throw new Error(this.#decoder.decode(this.#output(errorLength)));
  }

  #json<T>(length: number): T {
    return JSON.parse(this.#decoder.decode(this.#output(length))) as T;
  }
}
