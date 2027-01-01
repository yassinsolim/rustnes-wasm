/** Button bits as the emulator expects them. */
export const BUTTON = {
  a: 0x01,
  b: 0x02,
  select: 0x04,
  start: 0x08,
  up: 0x10,
  down: 0x20,
  left: 0x40,
  right: 0x80,
} as const;

export type ButtonName = keyof typeof BUTTON;

/** `KeyboardEvent.code` to button. */
export const KEYS: Readonly<Record<string, number>> = {
  ArrowRight: BUTTON.right,
  ArrowLeft: BUTTON.left,
  ArrowUp: BUTTON.up,
  ArrowDown: BUTTON.down,
  KeyX: BUTTON.a,
  KeyZ: BUTTON.b,
  ShiftLeft: BUTTON.select,
  ShiftRight: BUTTON.select,
  Enter: BUTTON.start,
};

/** sin(22.5°): splits the circle into eight equal directions. */
const DIAGONAL = Math.sin(Math.PI / 8);

/** D-pad bits for a point relative to the centre, with the radius as 1. */
export function dpadMask(x: number, y: number): number {
  const distance = Math.hypot(x, y);
  if (distance < 0.18) return 0;
  let mask = 0;
  if (x / distance > DIAGONAL) mask |= BUTTON.right;
  if (x / distance < -DIAGONAL) mask |= BUTTON.left;
  if (y / distance > DIAGONAL) mask |= BUTTON.down;
  if (y / distance < -DIAGONAL) mask |= BUTTON.up;
  return mask;
}

type PadState = Pick<Gamepad, "axes" | "mapping"> & { buttons: readonly Pick<GamepadButton, "pressed">[] };

const GAMEPAD_BUTTONS: readonly (readonly [index: number, mask: number])[] = [
  [0, BUTTON.a],
  [1, BUTTON.b],
  [2, BUTTON.b],
  [3, BUTTON.a],
  [8, BUTTON.select],
  [9, BUTTON.start],
  [12, BUTTON.up],
  [13, BUTTON.down],
  [14, BUTTON.left],
  [15, BUTTON.right],
];
const TRIGGER_LEFT = 6;
const TRIGGER_RIGHT = 7;
const STICK_DEAD_ZONE = 0.4;

/**
 * Reads a gamepad. Devices without the standard mapping are ignored: pedals and
 * wheels also show up as gamepads, and their resting axes would hold a direction.
 */
export function gamepadState(pad: PadState): { mask: number; fast: boolean; rewind: boolean } {
  if (pad.mapping !== "standard") return { mask: 0, fast: false, rewind: false };
  let mask = 0;
  for (const [index, bit] of GAMEPAD_BUTTONS) {
    if (pad.buttons[index]?.pressed) mask |= bit;
  }
  const [x = 0, y = 0] = pad.axes;
  if (Math.hypot(x, y) > STICK_DEAD_ZONE) mask |= dpadMask(x, y);
  return {
    mask,
    fast: pad.buttons[TRIGGER_RIGHT]?.pressed ?? false,
    rewind: pad.buttons[TRIGGER_LEFT]?.pressed ?? false,
  };
}

/**
 * Merges input sources. A press that ends before the next frame still counts
 * for that frame, so quick taps are never lost.
 */
export class InputMixer {
  readonly #held = new Map<string, number>();
  #tapped = 0;

  /** Sets the buttons one source (a key, a finger, a gamepad) holds down. */
  set(source: string, mask: number): void {
    if (mask === 0) {
      this.#held.delete(source);
    } else {
      this.#held.set(source, mask);
      this.#tapped |= mask;
    }
  }

  releaseAll(): void {
    this.#held.clear();
  }

  get held(): number {
    let mask = 0;
    for (const bits of this.#held.values()) mask |= bits;
    return mask;
  }

  /** Buttons for the next frame. */
  poll(): number {
    const mask = this.held | this.#tapped;
    this.#tapped = 0;
    return mask;
  }
}
