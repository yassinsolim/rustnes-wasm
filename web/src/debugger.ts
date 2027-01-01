import { type Emulator, type Inspection, NAMETABLES, PATTERNS } from "./core.ts";
import { byId, setText } from "./dom.ts";
import { hex, spriteInfo, tileInfo } from "./format.ts";

const REGISTERS = [
  ["a", "A"], ["x", "X"], ["y", "Y"], ["sp", "SP"], ["pc", "PC"], ["p", "P"],
  ["cyc", "CYC"], ["sl", "SL"], ["dot", "DOT"], ["ctrl", "CTRL"], ["mask", "MASK"],
] as const;
const FLAGS = [["N", 0x80], ["V", 0x40], ["U", 0x20], ["B", 0x10], ["D", 0x08], ["I", 0x04], ["Z", 0x02], ["C", 0x01]] as const;
const CHANNELS = [["Pulse 1", 15], ["Pulse 2", 15], ["Triangle", 15], ["Noise", 15], ["DMC", 127]] as const;
const PALETTES = 8;

/** Renders the machine state into the debugger panel. */
export class DebugView {
  /** Called when the visitor picks another palette for the pattern tables. */
  onPalette: () => void = () => {};
  readonly #registers = new Map<string, HTMLElement>();
  readonly #flags: HTMLElement[] = [];
  readonly #meters: HTMLMeterElement[] = [];
  readonly #swatches: HTMLElement[] = [];
  readonly #code = byId<HTMLOListElement>("code");
  readonly #sprites = byId<HTMLTableSectionElement>("sprites");
  readonly #patterns = byId<HTMLCanvasElement>("patterns");
  readonly #patternContext = this.#patterns.getContext("2d")!;
  readonly #nametableContext = byId<HTMLCanvasElement>("nametables").getContext("2d")!;
  #palette = 0;

  constructor() {
    for (const [id, name] of REGISTERS) {
      const pair = document.createElement("div");
      const term = document.createElement("dt");
      const value = document.createElement("dd");
      term.textContent = name;
      value.dataset.register = id;
      pair.append(term, value);
      byId("registers").append(pair);
      this.#registers.set(id, value);
    }
    for (const [name] of FLAGS) {
      const pill = document.createElement("span");
      pill.textContent = name;
      byId("flags").append(pill);
      this.#flags.push(pill);
    }
    for (const [name, max] of CHANNELS) {
      const label = document.createElement("label");
      const meter = document.createElement("meter");
      meter.max = max;
      label.append(name, meter);
      byId("meters").append(label);
      this.#meters.push(meter);
    }
    for (let palette = 0; palette < PALETTES; palette++) {
      const button = document.createElement("button");
      button.type = "button";
      button.setAttribute("aria-label", `${palette < 4 ? "Background" : "Sprite"} palette ${palette & 3}`);
      button.setAttribute("aria-pressed", String(palette === 0));
      for (let i = 0; i < 4; i++) {
        const swatch = document.createElement("i");
        button.append(swatch);
        this.#swatches.push(swatch);
      }
      button.addEventListener("click", () => this.#choosePalette(palette));
      byId("swatches").append(button);
    }
    this.#patterns.addEventListener("pointermove", (event) => {
      const scale = PATTERNS.width / this.#patterns.clientWidth;
      const column = Math.min(31, Math.max(0, Math.floor((event.offsetX * scale) / 8)));
      const row = Math.min(15, Math.max(0, Math.floor((event.offsetY * scale) / 8)));
      byId("tile-info").textContent = tileInfo(((column >> 4) << 8) | (row << 4) | (column & 15));
    });
  }

  update(emulator: Emulator, paused: boolean): void {
    const state = emulator.inspect();
    const values: Record<(typeof REGISTERS)[number][0], string> = {
      a: hex(state.a, 2),
      x: hex(state.x, 2),
      y: hex(state.y, 2),
      sp: hex(state.sp, 2),
      pc: hex(state.pc, 4),
      p: hex(state.p, 2),
      cyc: String(state.cycles),
      sl: String(state.scanline),
      dot: String(state.dot),
      ctrl: hex(state.ctrl, 2),
      mask: hex(state.mask, 2),
    };
    for (const [id] of REGISTERS) setText(this.#registers.get(id)!, values[id]);
    FLAGS.forEach(([, bit], i) => this.#flags[i]!.classList.toggle("on", (state.p & bit) !== 0));
    const condition = state.jammed ? "CPU jammed" : paused ? "Paused" : "Running";
    setText(byId("cpu-status"), `${condition}, banks ${state.banks.join(" ")}, ${state.mirroring.toLowerCase()} mirroring`);
    state.levels.forEach((level, i) => (this.#meters[i]!.value = level));
    this.#updateCode(state);
    this.#updatePalette(state);
    this.#updateSprites(state);
    const patterns = new Uint8ClampedArray(emulator.patterns(this.#palette));
    this.#patternContext.putImageData(new ImageData(patterns, PATTERNS.width, PATTERNS.height), 0, 0);
    const nametables = new Uint8ClampedArray(emulator.nametables());
    this.#nametableContext.putImageData(new ImageData(nametables, NAMETABLES.width, NAMETABLES.height), 0, 0);
  }

  #choosePalette(palette: number): void {
    this.#palette = palette;
    [...byId("swatches").children].forEach((button, i) => button.setAttribute("aria-pressed", String(i === palette)));
    this.onPalette();
  }

  #updateCode(state: Inspection): void {
    while (this.#code.children.length < state.code.length) {
      const row = document.createElement("li");
      row.append(...["address", "bytes", "text"].map((className) => {
        const cell = document.createElement("span");
        cell.className = className;
        return cell;
      }));
      this.#code.append(row);
    }
    state.code.forEach((line, i) => {
      const [address, bytes, text] = this.#code.children[i]!.children as unknown as HTMLElement[];
      setText(address!, hex(line.address, 4));
      setText(bytes!, line.bytes.map((byte) => hex(byte, 2)).join(" "));
      setText(text!, line.text);
    });
  }

  #updatePalette(state: Inspection): void {
    state.palette.forEach(({ index, rgb }, i) => {
      const swatch = this.#swatches[i]!;
      const title = `$${hex(0x3f00 + i, 4)}: colour $${hex(index, 2)}`;
      if (swatch.title === title) return;
      swatch.title = title;
      swatch.style.background = rgb;
    });
  }

  #updateSprites(state: Inspection): void {
    const rows = this.#sprites.rows;
    while (rows.length < state.sprites.length) {
      const row = this.#sprites.insertRow();
      for (let i = 0; i < 7; i++) row.insertCell();
    }
    let visible = 0;
    state.sprites.forEach((bytes, i) => {
      const sprite = spriteInfo(bytes);
      if (sprite.onScreen) visible++;
      const row = rows[i]!;
      row.classList.toggle("hidden", !sprite.onScreen);
      const { x, y, tile, palette, flip, layer } = sprite;
      [`${i}`, `${x}`, `${y}`, hex(tile, 2), `${palette}`, flip, layer].forEach((text, column) => {
        setText(row.cells[column]!, text);
      });
    });
    setText(byId("sprite-count"), `${visible} of 64 on screen, ${state.tallSprites ? "8×16" : "8×8"}`);
  }
}
