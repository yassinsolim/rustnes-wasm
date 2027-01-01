import { readFileSync } from "node:fs";
import { beforeEach, describe, expect, it } from "vitest";
import { Emulator, SCREEN } from "../src/core.ts";
import { BUTTON } from "../src/input.ts";

const wasm = new WebAssembly.Module(readFileSync(new URL("../src/wasm/rustnes.wasm", import.meta.url)));
const published = ["galactic-vanguard", "neon-dodger-arena", "chiptune-studio"].map(
  (id) => new Uint8Array(readFileSync(new URL(`../../roms/${id}.nes`, import.meta.url))),
);

let emulator: Emulator;
beforeEach(() => {
  emulator = new Emulator(new WebAssembly.Instance(wasm));
});

function run(frames: number, buttons = 0): void {
  emulator.setButtons(buttons);
  for (let i = 0; i < frames; i++) emulator.runFrame();
}

/** An iNES file with one 16 KiB program bank at $C000 and character RAM. */
function rom(program: number[], flags = 0): Uint8Array {
  const file = new Uint8Array(16 + 0x4000);
  file.set([0x4e, 0x45, 0x53, 0x1a, 1, 0, flags]);
  file.set(program, 16);
  file.set([0x00, 0xc0], 16 + 0x3ffc);
  return file;
}
const BATTERY = 0x02;
const LOOP = [0x4c, 0x00, 0xc0];

describe("Emulator through WebAssembly", () => {
  it("contains exactly the ROM files in roms/", () => {
    published.forEach((file, i) => expect(Buffer.compare(emulator.homebrew(i), file)).toBe(0));
  });

  it.each([0, 1, 2])("boots homebrew %i and draws a colourful picture", (index) => {
    const info = emulator.loadRom(emulator.homebrew(index));
    expect(info).toMatchObject({ mapper: 0, board: "NROM", prgSize: 0x4000, chrSize: 0x2000, battery: false });
    run(70);
    const picture = new Uint32Array(emulator.screen().slice().buffer);
    expect(picture).toHaveLength(SCREEN.width * SCREEN.height);
    expect(new Set(picture).size).toBeGreaterThanOrEqual(5);
  });

  it("explains a bad file and keeps the old cartridge running", () => {
    emulator.loadRom(emulator.homebrew(0));
    const before = emulator.saveState();
    expect(() => emulator.loadRom(new Uint8Array(10))).toThrow("not an iNES file");
    expect(() => emulator.loadRom(new Uint8Array(0))).toThrow("not an iNES file");
    expect(() => emulator.loadRom(rom(LOOP, 0x50))).toThrow("mapper 5 is not supported");
    expect(Buffer.compare(emulator.saveState(), before)).toBe(0);
  });

  it("steps one instruction and disassembles at PC", () => {
    emulator.loadRom(rom([0xa9, 0x82, 0xea])); // LDA #$82, NOP
    expect(emulator.inspect()).toMatchObject({ pc: 0xc000, sp: 0xfd });
    expect(emulator.inspect().code[0]).toEqual({ address: 0xc000, bytes: [0xa9, 0x82], text: "LDA #$82" });
    expect(emulator.step()).toBe(2);
    const after = emulator.inspect();
    expect(after).toMatchObject({ pc: 0xc002, a: 0x82 });
    expect(after.p & 0x82).toBe(0x80);
  });

  it("replays identically from a saved state", () => {
    emulator.loadRom(emulator.homebrew(0));
    run(60);
    run(4, BUTTON.start);
    run(60);
    const state = emulator.saveState();
    run(90, BUTTON.left | BUTTON.a);
    const expected = emulator.saveState();
    emulator.loadState(state);
    run(90, BUTTON.left | BUTTON.a);
    expect(Buffer.compare(emulator.saveState(), expected)).toBe(0);
  });

  it("rewinds ten seconds frame by frame, and no further", () => {
    emulator.loadRom(emulator.homebrew(1));
    run(60);
    run(5, BUTTON.start);
    const states: Uint8Array[] = [];
    for (let i = 0; i < 620; i++) {
      run(1, i & 32 ? BUTTON.up : BUTTON.right);
      states.push(emulator.saveState());
    }
    const length = emulator.rewindLength;
    expect(length / 60.1).toBeCloseTo(10, 1);
    for (let back = 1; back <= length; back++) {
      expect(emulator.rewindFrame()).toBe(true);
      if (back % 100 === 1) {
        expect(Buffer.compare(emulator.saveState(), states[states.length - 1 - back]!)).toBe(0);
      }
    }
    expect(emulator.rewindFrame()).toBe(false);
    run(1);
    expect(emulator.rewindLength).toBe(1);
  });

  it("starts a new recording with every cartridge", () => {
    emulator.loadRom(emulator.homebrew(0));
    run(20);
    emulator.loadRom(emulator.homebrew(1));
    expect(emulator.rewindLength).toBe(0);
    expect(emulator.rewindFrame()).toBe(false);
  });

  it("refuses a state from another game without changing anything", () => {
    emulator.loadRom(emulator.homebrew(1));
    const foreign = emulator.saveState();
    emulator.loadRom(emulator.homebrew(0));
    run(10);
    const before = emulator.saveState();
    expect(() => emulator.loadState(foreign)).toThrow("different ROM");
    expect(() => emulator.loadState(before.slice(0, 100))).toThrow("damaged");
    expect(Buffer.compare(emulator.saveState(), before)).toBe(0);
  });

  it("produces 734 samples of audio per frame, and hands them over once", () => {
    emulator.loadRom(emulator.homebrew(2));
    run(60);
    emulator.takeAudio();
    run(10);
    const samples = emulator.takeAudio();
    expect(Math.abs(samples.length - 7338)).toBeLessThan(5);
    expect(Math.max(...samples) - Math.min(...samples)).toBeGreaterThan(0.05);
    expect(Math.max(...samples.map(Math.abs))).toBeLessThanOrEqual(1);
    expect(emulator.takeAudio()).toHaveLength(0);
  });

  it("round-trips battery RAM and returns null without a battery", () => {
    emulator.loadRom(emulator.homebrew(0));
    expect(emulator.exportBattery()).toBeNull();
    emulator.loadRom(rom(LOOP, BATTERY));
    const save = Uint8Array.from({ length: 0x2000 }, (_, i) => i & 0xff);
    expect(emulator.importBattery(save)).toBe(true);
    expect(Buffer.compare(emulator.exportBattery()!, save)).toBe(0);
    expect(emulator.importBattery(new Uint8Array(5))).toBe(false);
  });

  it("exposes palettes, sprites and both tile pictures to the debugger", () => {
    emulator.loadRom(emulator.homebrew(0));
    run(70);
    const { palette, sprites, levels } = emulator.inspect();
    expect(palette).toHaveLength(32);
    expect(palette.every(({ index, rgb }) => index < 64 && /^#[0-9a-f]{6}$/.test(rgb))).toBe(true);
    expect(sprites).toHaveLength(64);
    expect(sprites.some(([y]) => y < 239)).toBe(true);
    expect(levels).toHaveLength(5);
    const colors = (view: Uint8Array) => new Set(new Uint32Array(view.slice().buffer));
    expect(colors(emulator.patterns(0)).size).toBe(4);
    const other = emulator.patterns(0).slice();
    expect(Buffer.compare(emulator.patterns(5), other)).not.toBe(0);
    expect(colors(emulator.nametables()).size).toBeGreaterThan(4);
  });
});
