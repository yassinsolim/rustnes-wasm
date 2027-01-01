import { describe, expect, it } from "vitest";
import { BUTTON, InputMixer, dpadMask, gamepadState } from "../src/input.ts";

describe("dpadMask", () => {
  it("ignores the centre and resolves eight directions", () => {
    expect(dpadMask(0.05, -0.1)).toBe(0);
    expect(dpadMask(0.8, 0.1)).toBe(BUTTON.right);
    expect(dpadMask(-0.8, 0.1)).toBe(BUTTON.left);
    expect(dpadMask(0, -0.8)).toBe(BUTTON.up);
    expect(dpadMask(0, 0.8)).toBe(BUTTON.down);
    expect(dpadMask(0.5, -0.5)).toBe(BUTTON.right | BUTTON.up);
    expect(dpadMask(-0.5, 0.5)).toBe(BUTTON.left | BUTTON.down);
  });
});

describe("gamepadState", () => {
  const pad = (pressed: number[], axes = [0, 0]) => ({
    mapping: "standard" as const,
    axes,
    buttons: Array.from({ length: 17 }, (_, i) => ({ pressed: pressed.includes(i) })),
  });

  it("maps the standard layout", () => {
    expect(gamepadState(pad([0, 14, 9]))).toEqual({ mask: BUTTON.a | BUTTON.left | BUTTON.start, fast: false, rewind: false });
    expect(gamepadState(pad([7])).fast).toBe(true);
    expect(gamepadState(pad([6])).rewind).toBe(true);
  });

  it("uses the stick only outside its dead zone", () => {
    expect(gamepadState(pad([], [0.3, 0])).mask).toBe(0);
    expect(gamepadState(pad([], [-0.9, 0])).mask).toBe(BUTTON.left);
  });

  it("ignores pedals and wheels, whose axes rest at the end of their travel", () => {
    expect(gamepadState({ mapping: "", axes: [-1, -1], buttons: [{ pressed: true }] })).toEqual({ mask: 0, fast: false, rewind: false });
  });

  it("accepts pads with fewer buttons and no axes", () => {
    expect(gamepadState({ mapping: "standard", axes: [], buttons: [{ pressed: true }] }).mask).toBe(BUTTON.a);
  });
});

describe("InputMixer", () => {
  it("delivers a tap shorter than a frame exactly once", () => {
    const input = new InputMixer();
    input.set("KeyX", BUTTON.a);
    input.set("KeyX", 0);
    expect(input.poll()).toBe(BUTTON.a);
    expect(input.poll()).toBe(0);
  });

  it("keeps a button held until every source lets go", () => {
    const input = new InputMixer();
    input.set("KeyX", BUTTON.a);
    input.set("gamepad", BUTTON.a | BUTTON.up);
    input.poll();
    input.set("KeyX", 0);
    expect(input.poll()).toBe(BUTTON.a | BUTTON.up);
    input.releaseAll();
    expect(input.poll()).toBe(0);
  });
});
