import "@fontsource/saira-semi-condensed/latin-500.css";
import "@fontsource/saira-semi-condensed/latin-700.css";
import "@fontsource/saira-semi-condensed/latin-800.css";
import "@fontsource/jetbrains-mono/latin-400.css";
import { AudioOutput } from "./audio.ts";
import { type CartridgeInfo, Emulator, FRAME_RATE, SCREEN } from "./core.ts";
import { DebugView } from "./debugger.ts";
import { byId, setText } from "./dom.ts";
import { kib } from "./format.ts";
import { BUTTON, type ButtonName, InputMixer, KEYS, dpadMask, gamepadState } from "./input.ts";
import { Pacer } from "./pacer.ts";
import { DISPLAYS, type Display, Screen } from "./screen.ts";
import { Store } from "./storage.ts";
import wasmUrl from "./wasm/rustnes.wasm?url";

const HOMEBREW = [
  { name: "Galactic Vanguard", text: "Space shooter. A fires." },
  { name: "Neon Dodger Arena", text: "Grab gems, dodge orbs. A dashes." },
  { name: "2A03 Chiptune & Sprite Studio", text: "Play the sound chip." },
] as const;
const MAX_ROM_BYTES = 8 * 1024 * 1024;
const FAST_SPEED = 4;
const DEBUG_INTERVAL_MS = 66;
const BATTERY_INTERVAL_MS = 5000;

const store = new Store(localStorage);
const settings = store.readSettings({
  display: "crt",
  volume: 70,
  muted: false,
  debugger: window.matchMedia("(min-width: 1100px)").matches,
});

const emulator = await Emulator.load(wasmUrl);
const canvas = byId<HTMLCanvasElement>("screen");
const screen = new Screen(canvas);
const debugView = new DebugView();
const audio = new AudioOutput();
const pacer = new Pacer();
const input = new InputMixer();

let cartridge: CartridgeInfo;
let paused = false;
let keyFast = false;
let padFast = false;
const rewindHeldBy = new Set<string>();
let frameCount = 0;
let lastDebug = 0;
let lastBattery = 0;

audio.onLevel = (buffered, target) => pacer.followAudio(buffered, target);

function say(text: string): void {
  byId("message").textContent = text;
}

function paint(): void {
  screen.draw(emulator.screen());
  const seconds = emulator.rewindLength / FRAME_RATE;
  byId<HTMLMeterElement>("tape").value = seconds;
  setText(byId("tape-time"), `${seconds.toFixed(1)} s`);
  setText(byId("osd-time"), `${seconds.toFixed(1)} s`);
}

function refreshDebugger(): void {
  if (settings.debugger) debugView.update(emulator, paused);
}

// ------------------------------------------------------------- cartridges

function saveBattery(): void {
  if (!cartridge?.battery) return;
  const data = emulator.exportBattery();
  if (data && !store.write("battery", cartridge.id, data)) {
    say("Browser storage is full, so this game's save could not be kept.");
  }
}

function insert(rom: Uint8Array, name: string, homebrew: number | null): void {
  saveBattery();
  cartridge = emulator.loadRom(rom);
  const save = cartridge.battery ? store.read("battery", cartridge.id) : null;
  if (save) emulator.importBattery(save);
  pacer.restart();
  setPaused(false);
  document.querySelectorAll<HTMLElement>("#carts button").forEach((button, i) => {
    button.setAttribute("aria-pressed", String(i === homebrew));
  });
  const { board, mapper, prgSize, chrSize } = cartridge;
  const chr = chrSize > 0 ? `${kib(chrSize)} CHR` : "CHR RAM";
  say(`${name} is running. Mapper ${mapper} (${board}), ${kib(prgSize)} PRG, ${chr}.`);
}

async function insertFile(file: File): Promise<void> {
  try {
    if (file.size > MAX_ROM_BYTES) throw new Error("file is larger than 8 MiB");
    const rom = new Uint8Array(await file.arrayBuffer());
    insert(rom, file.name, null);
  } catch (error) {
    say(`${file.name} was not loaded: ${(error as Error).message}.`);
  }
}

/** Label art is a real screenshot of each game's title screen. */
function buildShelf(): void {
  HOMEBREW.forEach((game, index) => {
    const rom = emulator.homebrew(index);
    emulator.loadRom(rom);
    for (let i = 0; i < 60; i++) emulator.runFrame();
    const art = document.createElement("canvas");
    art.width = SCREEN.width;
    art.height = SCREEN.height;
    const pixels = new Uint8ClampedArray(emulator.screen());
    art.getContext("2d")!.putImageData(new ImageData(pixels, SCREEN.width, SCREEN.height), 0, 0);
    const title = document.createElement("strong");
    title.textContent = game.name;
    const text = document.createElement("span");
    text.textContent = game.text;
    const button = document.createElement("button");
    button.type = "button";
    button.append(art, title, text);
    button.addEventListener("click", () => insert(rom, game.name, index));
    byId("carts").append(button);
  });
}

// ------------------------------------------------------------- settings

function applySettings(): void {
  screen.display = DISPLAYS.find((display) => display === settings.display) ?? "crt";
  press("#displays button", (button) => button.dataset.display === screen.display);
  byId<HTMLInputElement>("volume").value = String(settings.volume);
  byId("mute").setAttribute("aria-pressed", String(settings.muted));
  audio.setVolume(settings.muted ? 0 : settings.volume / 100);
  byId("bench").classList.toggle("debugging", settings.debugger);
  byId("debugger").hidden = !settings.debugger;
  byId("debugger-toggle").setAttribute("aria-expanded", String(settings.debugger));
  store.writeSettings(settings);
  if (cartridge) {
    paint();
    refreshDebugger();
  }
}

function change(update: Partial<typeof settings>): void {
  Object.assign(settings, update);
  applySettings();
}

function press(selector: string, active: (button: HTMLElement) => boolean): void {
  document.querySelectorAll<HTMLElement>(selector).forEach((button) => {
    button.setAttribute("aria-pressed", String(active(button)));
  });
}

document.querySelectorAll<HTMLButtonElement>("#displays button").forEach((button) => {
  button.disabled = !screen.hasShader;
  button.addEventListener("click", () => change({ display: button.dataset.display as Display }));
});
byId("volume").addEventListener("input", (event) => {
  change({ volume: Number((event.target as HTMLInputElement).value), muted: false });
});
byId("mute").addEventListener("click", () => change({ muted: !settings.muted }));
byId("debugger-toggle").addEventListener("click", () => change({ debugger: !settings.debugger }));
debugView.onPalette = refreshDebugger;

// ------------------------------------------------------------- running

function setPaused(value: boolean): void {
  paused = value;
  pacer.restart();
  const label = paused ? "Run" : "Pause";
  byId("pause").textContent = label;
  byId("debug-run").textContent = label;
  byId("tv").classList.toggle("paused", paused);
  refreshDebugger();
}

function stepOpcode(): void {
  setPaused(true);
  emulator.setButtons(input.poll());
  emulator.step();
  paint();
  refreshDebugger();
}

function stepFrame(): void {
  setPaused(true);
  emulator.setButtons(input.poll());
  emulator.runFrame();
  emulator.dropAudio();
  paint();
  refreshDebugger();
}

function saveState(): void {
  const kept = store.write("state", cartridge.id, emulator.saveState());
  say(kept ? `State saved at ${new Date().toLocaleTimeString()}.` : "Browser storage is full, so the state was not saved.");
}

function loadState(): void {
  const state = store.read("state", cartridge.id);
  if (!state) {
    say("There is no saved state for this cartridge yet.");
    return;
  }
  try {
    emulator.loadState(state);
    emulator.dropAudio();
    paint();
    refreshDebugger();
    say("State loaded.");
  } catch (error) {
    say(`The state was not loaded: ${(error as Error).message}.`);
  }
}

function pollGamepads(): void {
  let mask = 0;
  padFast = false;
  let rewind = false;
  for (const pad of navigator.getGamepads()) {
    if (!pad) continue;
    const state = gamepadState(pad);
    mask |= state.mask;
    padFast ||= state.fast;
    rewind ||= state.rewind;
  }
  input.set("gamepad", mask);
  holdRewind("gamepad", rewind);
}

function holdRewind(source: string, held: boolean): void {
  const before = rewindHeldBy.size;
  if (held) rewindHeldBy.add(source);
  else rewindHeldBy.delete(source);
  if ((before > 0) === (rewindHeldBy.size > 0)) return;
  pacer.restart();
  byId("osd").hidden = rewindHeldBy.size === 0;
  byId("rewind").classList.toggle("pressed", rewindHeldBy.size > 0);
  refreshDebugger();
}

function rewindFrames(count: number): void {
  for (let i = 0; i < count && emulator.rewindFrame(); i++);
  emulator.dropAudio();
}

function runFrames(count: number): void {
  const playing = audio.playing;
  for (let i = 0; i < count; i++) {
    emulator.setButtons(input.poll());
    emulator.runFrame();
    // While fast-forwarding, playing one frame in four keeps the pitch right.
    if (playing && frameCount++ % pacer.speed === 0) audio.play(emulator.takeAudio());
    else emulator.dropAudio();
  }
}

function tick(now: number): void {
  requestAnimationFrame(tick);
  pollGamepads();
  showButtons();
  const rewinding = rewindHeldBy.size > 0;
  if (paused && !rewinding) return;
  pacer.speed = (keyFast || padFast) && !rewinding ? FAST_SPEED : 1;
  const frames = pacer.due(now);
  if (frames > 0) {
    if (rewinding) rewindFrames(frames);
    else runFrames(frames);
    paint();
  }
  if (now - lastDebug >= DEBUG_INTERVAL_MS) {
    lastDebug = now;
    refreshDebugger();
  }
  if (now - lastBattery >= BATTERY_INTERVAL_MS) {
    lastBattery = now;
    saveBattery();
  }
}

byId("pause").addEventListener("click", () => setPaused(!paused));
byId("debug-run").addEventListener("click", () => setPaused(!paused));
byId("step").addEventListener("click", stepOpcode);
byId("step-frame").addEventListener("click", stepFrame);
byId("save-state").addEventListener("click", saveState);
byId("load-state").addEventListener("click", loadState);
byId("reset").addEventListener("click", () => {
  emulator.reset();
  paint();
  refreshDebugger();
  say("Console reset.");
});
// ------------------------------------------------------------- input

const pads = [...document.querySelectorAll<HTMLElement | SVGElement>("#controller [data-button]")];
let shown = 0;

/** Lights the controller's own buttons for every input source. */
function showButtons(): void {
  const held = input.held;
  if (held === shown) return;
  shown = held;
  for (const pad of pads) {
    pad.classList.toggle("pressed", (held & BUTTON[pad.dataset.button as ButtonName]) !== 0);
  }
}

const SHORTCUTS: Readonly<Record<string, () => void>> = {
  F5: saveState,
  F8: loadState,
  KeyP: () => setPaused(!paused),
  KeyN: stepOpcode,
  KeyM: () => change({ muted: !settings.muted }),
};

/**
 * Keys belong to the game unless a page control has keyboard focus. Then Tab,
 * Enter and the arrows must keep their usual meaning.
 */
function gameHasKeyboard(): boolean {
  const focused = document.activeElement;
  return focused === null || focused === document.body || focused === canvas;
}

window.addEventListener("keydown", (event) => {
  if (event.ctrlKey || event.metaKey || event.altKey) return;
  const shortcut = SHORTCUTS[event.code];
  if (shortcut) {
    event.preventDefault();
    if (!event.repeat || event.code === "KeyN") shortcut();
    return;
  }
  if (!gameHasKeyboard()) return;
  if (event.code === "Backspace") {
    event.preventDefault();
    holdRewind("keyboard", true);
    return;
  }
  const mask = KEYS[event.code];
  if (mask !== undefined) {
    event.preventDefault();
    if (!event.repeat) input.set(event.code, mask);
  } else if (event.code === "Tab" && !event.shiftKey) {
    event.preventDefault();
    keyFast = true;
  }
});
window.addEventListener("keyup", (event) => {
  input.set(event.code, 0);
  if (event.code === "Tab") keyFast = false;
  if (event.code === "Backspace") holdRewind("keyboard", false);
});
window.addEventListener("blur", () => {
  input.releaseAll();
  keyFast = false;
  for (const source of [...rewindHeldBy]) holdRewind(source, false);
});

// After a mouse or touch press on a control, the keyboard goes back to the game.
document.addEventListener("click", (event) => {
  if (event.detail > 0) (document.activeElement as HTMLElement | null)?.blur();
});
document.addEventListener("pointerup", (event) => {
  if (event.target instanceof HTMLInputElement) event.target.blur();
});

for (const name of ["pointerdown", "keydown"]) {
  window.addEventListener(name, () => {
    audio.start().catch(() => say("This browser did not allow sound."));
  });
}

function trackPointer(element: HTMLElement, mask: (event: PointerEvent) => number): void {
  const source = (event: PointerEvent) => `pointer${event.pointerId}`;
  element.addEventListener("pointerdown", (event) => {
    event.preventDefault();
    element.setPointerCapture(event.pointerId);
    input.set(source(event), mask(event));
  });
  element.addEventListener("pointermove", (event) => {
    if (element.hasPointerCapture(event.pointerId)) input.set(source(event), mask(event));
  });
  for (const end of ["pointerup", "pointercancel"] as const) {
    element.addEventListener(end, (event) => input.set(source(event), 0));
  }
  element.addEventListener("contextmenu", (event) => event.preventDefault());
}

trackPointer(byId("dpad"), (event) => {
  const box = byId("dpad").getBoundingClientRect();
  const radius = box.width / 2;
  return dpadMask((event.clientX - box.left - radius) / radius, (event.clientY - box.top - radius) / radius);
});
document.querySelectorAll<HTMLElement>("#controller button[data-button]").forEach((button) => {
  trackPointer(button, () => BUTTON[button.dataset.button as ButtonName]);
});

const rewindButton = byId("rewind");
rewindButton.addEventListener("pointerdown", (event) => {
  rewindButton.setPointerCapture(event.pointerId);
  holdRewind("button", true);
});
for (const end of ["pointerup", "pointercancel"] as const) {
  rewindButton.addEventListener(end, () => holdRewind("button", false));
}
rewindButton.addEventListener("contextmenu", (event) => event.preventDefault());
rewindButton.addEventListener("keydown", (event) => {
  if (event.code === "Space" || event.code === "Enter") holdRewind("button", true);
});
rewindButton.addEventListener("keyup", () => holdRewind("button", false));
rewindButton.addEventListener("blur", () => holdRewind("button", false));

window.addEventListener("gamepadconnected", ({ gamepad }) => {
  if (gamepad.mapping !== "standard") return;
  byId("gamepad").textContent = `Connected: ${gamepad.id}`;
});
window.addEventListener("gamepaddisconnected", ({ gamepad }) => {
  if (gamepad.mapping !== "standard") return;
  byId("gamepad").textContent = "Gamepad disconnected.";
});

// ------------------------------------------------------------- files

byId<HTMLInputElement>("rom-file").addEventListener("change", (event) => {
  const field = event.target as HTMLInputElement;
  const file = field.files?.[0];
  if (file) void insertFile(file);
  field.value = "";
});
const drop = byId("drop");
window.addEventListener("dragover", (event) => {
  event.preventDefault();
  drop.hidden = false;
});
window.addEventListener("dragleave", (event) => {
  if (event.relatedTarget === null) drop.hidden = true;
});
window.addEventListener("drop", (event) => {
  event.preventDefault();
  drop.hidden = true;
  const file = event.dataTransfer?.files[0];
  if (file) void insertFile(file);
});

window.addEventListener("resize", () => paint());
window.addEventListener("pagehide", saveBattery);
document.addEventListener("visibilitychange", () => {
  if (document.hidden) saveBattery();
});

buildShelf();
applySettings();
insert(emulator.homebrew(0), HOMEBREW[0].name, 0);
requestAnimationFrame(tick);
