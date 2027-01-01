import { mkdirSync } from "node:fs";
import { type Page, expect, test } from "@playwright/test";

const SHOTS = process.env.SHOT_DIR;
const PREFIX = process.env.SHOT_PREFIX ?? "local";
if (SHOTS) mkdirSync(SHOTS, { recursive: true });

/** OAM slots of the players. In Galactic Vanguard slot 0 marks the screen split. */
const SHIP = 1;
const DODGER = 0;

const problems: string[] = [];

test.beforeEach(async ({ page }) => {
  problems.length = 0;
  page.on("console", (message) => {
    // Software WebGL remarks on the slow canvas read-back that `picture` does.
    if (message.text().includes("GPU stall due to ReadPixels")) return;
    if (message.type() === "error" || message.type() === "warning") problems.push(`console: ${message.text()}`);
  });
  page.on("pageerror", (error) => problems.push(`page: ${error.message}`));
  page.on("requestfailed", (request) => problems.push(`request: ${request.url()}`));
  page.on("response", (response) => {
    if (response.status() >= 400) problems.push(`${response.status()}: ${response.url()}`);
  });
  await page.goto("./");
  await expect(message(page)).toContainText("Galactic Vanguard is running.");
});

test.afterEach(() => expect(problems).toEqual([]));

const message = (page: Page) => page.locator("#message");
const register = (page: Page, name: string) => page.locator(`[data-register=${name}]`);

/** The picture as the page shows it. */
const picture = (page: Page) => page.locator("#screen").evaluate((c: HTMLCanvasElement) => c.toDataURL());

/** Number of different colours on a canvas. */
const colors = (page: Page, selector: string) =>
  page.locator(selector).evaluate((source: HTMLCanvasElement) => {
    const copy = new OffscreenCanvas(source.width, source.height).getContext("2d")!;
    copy.drawImage(source, 0, 0);
    return new Set(new Uint32Array(copy.getImageData(0, 0, source.width, source.height).data.buffer)).size;
  });

async function spriteX(page: Page, slot: number): Promise<number> {
  return Number(await page.locator("#sprites tr").nth(slot).locator("td").nth(1).innerText());
}

const seconds = async (page: Page) => parseFloat(await page.locator("#tape-time").innerText());

async function insert(page: Page, name: string): Promise<void> {
  await page.getByRole("button", { name }).click();
  await expect(message(page)).toContainText(`${name} is running.`);
}

/** Waits for the title screen, presses Start and waits for the game. */
async function start(page: Page): Promise<void> {
  await expect.poll(() => seconds(page)).toBeGreaterThan(1);
  await page.keyboard.press("Enter");
  await page.waitForTimeout(500);
}

async function shot(page: Page, name: string): Promise<void> {
  if (SHOTS) await page.screenshot({ path: `${SHOTS}/${PREFIX}-${name}.png`, fullPage: true });
}

async function hold(page: Page, key: string, milliseconds: number): Promise<void> {
  await page.keyboard.down(key);
  await page.waitForTimeout(milliseconds);
  await page.keyboard.up(key);
}

test("Galactic Vanguard: the ship flies and fires", async ({ page }) => {
  await start(page);
  const from = await spriteX(page, SHIP);
  await hold(page, "ArrowRight", 400);
  await expect.poll(() => spriteX(page, SHIP)).toBeGreaterThan(from + 10);
  const before = await picture(page);
  await page.keyboard.down("KeyX");
  // The laser plays on the first pulse channel; the squadrons need a moment.
  await page.waitForTimeout(2500);
  expect(await picture(page)).not.toBe(before);
  await shot(page, "galactic-vanguard");
  await page.keyboard.up("KeyX");
});

test("Neon Dodger Arena: moves in eight directions", async ({ page }) => {
  await insert(page, "Neon Dodger Arena");
  await start(page);
  const before = await picture(page);
  const from = await spriteX(page, DODGER);
  await page.keyboard.down("ArrowUp");
  await hold(page, "ArrowLeft", 400);
  await page.keyboard.up("ArrowUp");
  await expect.poll(() => spriteX(page, DODGER)).toBeLessThan(from - 10);
  expect(await picture(page)).not.toBe(before);
  await shot(page, "neon-dodger-arena");
});

test("Chiptune Studio: A and B play the sound channels", async ({ page }) => {
  await insert(page, "2A03 Chiptune & Sprite Studio");
  await start(page);
  const level = (channel: number) =>
    page.locator("#meters meter").nth(channel).evaluate((meter: HTMLMeterElement) => meter.value);
  await expect.poll(() => level(2)).toBe(0);
  await page.keyboard.down("KeyX");
  await page.keyboard.down("KeyZ");
  await expect.poll(() => level(0)).toBeGreaterThan(0);
  await expect.poll(() => level(2)).toBeGreaterThan(0);
  await shot(page, "chiptune-studio");
  await page.keyboard.up("KeyX");
  await page.keyboard.up("KeyZ");
});

test("debugger pauses, steps one opcode at a time and shows video memory", async ({ page }) => {
  await start(page);
  await page.locator("#debug-run").click();
  await expect(page.locator("#cpu-status")).toContainText("Paused");
  const frozen = await picture(page);
  await page.waitForTimeout(200);
  expect(await picture(page)).toBe(frozen);

  const seen = new Set<string>();
  for (let i = 0; i < 12; i++) {
    const cycles = Number(await register(page, "cyc").innerText());
    await page.locator("#step").click();
    const spent = Number(await register(page, "cyc").innerText()) - cycles;
    expect(spent).toBeGreaterThanOrEqual(2);
    expect(spent).toBeLessThanOrEqual(8);
    const pc = await register(page, "pc").innerText();
    await expect(page.locator("#code li .address").first()).toHaveText(pc);
    seen.add(pc);
  }
  expect(seen.size).toBeGreaterThan(1);
  await page.locator("#step-frame").click();
  await expect(register(page, "sl")).toHaveText("241");

  expect(await colors(page, "#patterns")).toBe(4);
  expect(await colors(page, "#nametables")).toBeGreaterThan(4);
  const tiles = () => page.locator("#patterns").evaluate((c: HTMLCanvasElement) => c.toDataURL());
  const before = await tiles();
  await page.getByRole("button", { name: "Sprite palette 1" }).click();
  expect(await tiles()).not.toBe(before);
  await page.locator("#patterns").hover({ position: { x: 129, y: 1 } });
  await expect(page.locator("#tile-info")).toHaveText("Bank 1, tile $00 at $1000");
  await expect(page.locator("#swatches i")).toHaveCount(32);
  await expect(page.locator("#sprites tr")).toHaveCount(64);
  await shot(page, "debugger");
  await page.locator("#debug-run").click();
  await expect(page.locator("#cpu-status")).toContainText("Running");
});

test("save state brings back an earlier moment, also after a reload", async ({ page }) => {
  await page.keyboard.press("F8");
  await expect(message(page)).toHaveText("There is no saved state for this cartridge yet.");
  await start(page);
  await page.keyboard.press("KeyP");
  const saved = await picture(page);
  const cycles = await register(page, "cyc").innerText();
  await page.keyboard.press("F5");
  await expect(message(page)).toContainText("State saved");
  await page.keyboard.press("KeyP");
  await hold(page, "ArrowRight", 400);
  await page.keyboard.press("KeyP");
  expect(await picture(page)).not.toBe(saved);
  await page.keyboard.press("F8");
  await expect(message(page)).toHaveText("State loaded.");
  expect(await picture(page)).toBe(saved);
  await expect(register(page, "cyc")).toHaveText(cycles);

  await page.reload();
  await expect(message(page)).toContainText("Galactic Vanguard is running.");
  await page.keyboard.press("KeyP");
  await page.keyboard.press("F8");
  await expect(message(page)).toHaveText("State loaded.");
  expect(await picture(page)).toBe(saved);
});

test("holding Backspace or the button rewinds the game", async ({ page }) => {
  await start(page);
  const from = await spriteX(page, SHIP);
  await hold(page, "ArrowRight", 500);
  await expect.poll(() => spriteX(page, SHIP)).toBeGreaterThan(from + 10);
  const tape = await seconds(page);
  const cycles = Number(await register(page, "cyc").innerText());

  await page.keyboard.down("Backspace");
  await expect(page.locator("#osd")).toBeVisible();
  await expect.poll(() => spriteX(page, SHIP)).toBe(from);
  await shot(page, "rewind");
  await page.keyboard.press("KeyP");
  await page.keyboard.up("Backspace");
  await expect(page.locator("#osd")).toBeHidden();
  expect(await seconds(page)).toBeLessThan(tape);
  const rewound = Number(await register(page, "cyc").innerText());
  expect(rewound).toBeLessThan(cycles);

  const box = (await page.locator("#rewind").boundingBox())!;
  await page.mouse.move(box.x + 10, box.y + 10);
  await page.mouse.down();
  await expect.poll(() => seconds(page), { timeout: 15_000 }).toBe(0);
  await page.mouse.up();
  await page.keyboard.press("KeyP");
  await expect.poll(() => seconds(page)).toBeGreaterThan(0);
});

test("display modes change the picture and survive a reload", async ({ page }) => {
  await start(page);
  await page.keyboard.press("KeyP");
  const seen = new Set<string>();
  for (const name of ["CRT Trinitron", "Warm NTSC", "Crisp Pixels"]) {
    const button = page.getByRole("button", { name });
    await button.click();
    await expect(button).toHaveAttribute("aria-pressed", "true");
    seen.add(await picture(page));
    await shot(page, name.toLowerCase().replace(" ", "-"));
  }
  expect(seen.size).toBe(3);
  await page.reload();
  await expect(page.getByRole("button", { name: "Crisp Pixels" })).toHaveAttribute("aria-pressed", "true");
});

/** An iNES file whose program starts with `program` at $C000. */
function rom(program: number[]): Buffer {
  const file = Buffer.alloc(16 + 0x4000);
  file.set([0x4e, 0x45, 0x53, 0x1a, 1]);
  file.set(program, 16);
  file.set([0x00, 0xc0], 16 + 0x3ffc);
  return file;
}

test("loads the visitor's own ROM from the file picker and by dropping it", async ({ page }) => {
  const mimeType = "application/octet-stream";
  await page.locator("#rom-file").setInputFiles({ name: "mine.nes", mimeType, buffer: rom([0x4c, 0x00, 0xc0]) });
  await expect(message(page)).toHaveText("mine.nes is running. Mapper 0 (NROM), 16 KiB PRG, CHR RAM.");
  await expect(register(page, "pc")).toHaveText("C000");

  const bytes = [...rom([0xea, 0x4c, 0x01, 0xc0])];
  const transfer = await page.evaluateHandle((data) => {
    const files = new DataTransfer();
    files.items.add(new File([new Uint8Array(data)], "dropped.nes"));
    return files;
  }, bytes);
  await page.dispatchEvent("body", "dragover", { dataTransfer: transfer });
  await expect(page.locator("#drop")).toBeVisible();
  await page.dispatchEvent("body", "drop", { dataTransfer: transfer });
  await expect(page.locator("#drop")).toBeHidden();
  await expect(message(page)).toContainText("dropped.nes is running.");
  await expect(register(page, "pc")).toHaveText("C001");

  await page.locator("#rom-file").setInputFiles({ name: "notes.nes", mimeType, buffer: Buffer.from("hi") });
  await expect(message(page)).toHaveText("notes.nes was not loaded: not an iNES file.");
  await expect(register(page, "pc")).toHaveText("C001");
});

test("sound reaches the audio thread and the buffer stays filled", async ({ page }) => {
  await page.evaluate(() => {
    const levels: number[] = [];
    Object.assign(window, { levels });
    const connect = AudioWorkletNode.prototype.connect;
    AudioWorkletNode.prototype.connect = function (this: AudioWorkletNode, ...args: unknown[]) {
      this.port.addEventListener("message", ({ data }) => levels.push(data as number));
      return (connect as (...a: unknown[]) => AudioNode).apply(this, args);
    } as typeof connect;
  });
  await page.keyboard.press("Enter");
  const levels = () => page.evaluate(() => (window as unknown as { levels: number[] }).levels);
  await expect.poll(async () => (await levels()).length, { timeout: 10_000 }).toBeGreaterThan(40);
  expect(Math.max(...(await levels()))).toBeGreaterThan(500);
});

test.describe("phone", () => {
  test.use({ viewport: { width: 390, height: 844 }, hasTouch: true, isMobile: true });

  test("plays with the on-screen buttons and never scrolls sideways", async ({ page }) => {
    await expect(page.locator("#debugger")).toBeHidden();
    const overflow = await page.evaluate(() => document.documentElement.scrollWidth - window.innerWidth);
    expect(overflow).toBeLessThanOrEqual(0);
    await expect.poll(() => seconds(page)).toBeGreaterThan(1);
    await page.getByRole("button", { name: "Start", exact: true }).tap();
    await page.waitForTimeout(500);
    const before = await picture(page);
    const box = (await page.locator("#dpad").boundingBox())!;
    await page.mouse.move(box.x + box.width * 0.88, box.y + box.height / 2);
    await page.mouse.down();
    await expect(page.locator("[data-button=right]")).toHaveClass(/pressed/);
    await page.waitForTimeout(300);
    await page.mouse.up();
    await expect(page.locator("[data-button=right]")).not.toHaveClass(/pressed/);
    expect(await picture(page)).not.toBe(before);
    await shot(page, "phone");
  });
});
