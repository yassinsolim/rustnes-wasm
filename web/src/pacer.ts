import { FRAME_RATE } from "./core.ts";

/** Longest gap to catch up on; after a longer one (hidden tab) time is dropped. */
const MAX_GAP_MS = 100;
/** Largest speed change used to keep the audio buffer level; inaudible. */
const MAX_TRIM = 0.005;

/** Decides how many 60.1 Hz frames to run per display refresh. */
export class Pacer {
  speed = 1;
  #last: number | null = null;
  #budget = 0;
  #trim = 1;

  /** Frames due at `now` (milliseconds). */
  due(now: number): number {
    const gap = this.#last === null ? 0 : Math.min(Math.max(now - this.#last, 0), MAX_GAP_MS);
    this.#last = now;
    this.#budget += (gap / 1000) * FRAME_RATE * this.speed * this.#trim;
    const frames = Math.floor(this.#budget);
    this.#budget -= frames;
    return frames;
  }

  /** Forgets the past, for example after a pause. */
  restart(): void {
    this.#last = null;
    this.#budget = 0;
  }

  /**
   * The display clock and the sound card's drift apart. Runs slightly faster
   * while the audio buffer is below its target and slower while above.
   */
  followAudio(buffered: number, target: number): void {
    const error = Math.min(Math.max((target - buffered) / target, -1), 1);
    this.#trim = 1 + error * MAX_TRIM;
  }
}
