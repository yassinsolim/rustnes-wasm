import { describe, expect, it } from "vitest";
import { Pacer } from "../src/pacer.ts";

function framesIn(pacer: Pacer, seconds: number, refreshRate: number, start = 0): number {
  let frames = 0;
  for (let i = 0; i <= seconds * refreshRate; i++) frames += pacer.due(start + (i * 1000) / refreshRate);
  return frames;
}

describe("Pacer", () => {
  it.each([30, 60, 144, 240])("runs at 60.1 Hz on a %i Hz display", (refreshRate) => {
    const frames = framesIn(new Pacer(), 10, refreshRate);
    expect(Math.abs(frames - 601)).toBeLessThanOrEqual(1);
  });

  it("multiplies the rate by the speed", () => {
    const pacer = new Pacer();
    pacer.speed = 4;
    expect(Math.abs(framesIn(pacer, 10, 60) - 2404)).toBeLessThanOrEqual(1);
  });

  it("does not race to catch up after the tab was hidden", () => {
    const pacer = new Pacer();
    pacer.due(0);
    expect(pacer.due(60_000)).toBeLessThanOrEqual(6);
  });

  it("survives a clock that steps backwards", () => {
    const pacer = new Pacer();
    pacer.due(1000);
    expect(pacer.due(900)).toBe(0);
  });

  it("speeds up for a low audio buffer and slows down for a full one, by at most 0.5%", () => {
    const low = new Pacer();
    low.followAudio(0, 2646);
    const high = new Pacer();
    high.followAudio(1e6, 2646);
    const fast = framesIn(low, 100, 60);
    const slow = framesIn(high, 100, 60);
    expect(fast).toBeGreaterThan(6010);
    expect(slow).toBeLessThan(6010);
    expect(fast - slow).toBeLessThanOrEqual(62);
  });
});
