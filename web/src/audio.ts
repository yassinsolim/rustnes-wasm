import workletUrl from "./audio-worklet.js?url";
import { SAMPLE_RATE } from "./core.ts";

/** Buffered samples to aim for: 60 ms. */
const TARGET = Math.round(SAMPLE_RATE * 0.06);

export class AudioOutput {
  /** Called with the buffer level and its target, both in samples. */
  onLevel: (buffered: number, target: number) => void = () => {};
  #context: AudioContext | null = null;
  #gain: GainNode | null = null;
  #player: AudioWorkletNode | null = null;
  #volume = 1;

  /** Must first run inside a user gesture; later calls resume playback. */
  async start(): Promise<void> {
    if (this.#context) {
      if (this.#context.state === "suspended") await this.#context.resume();
      return;
    }
    const context = new AudioContext({ sampleRate: SAMPLE_RATE, latencyHint: "interactive" });
    this.#context = context;
    await context.audioWorklet.addModule(workletUrl);
    this.#gain = new GainNode(context, { gain: this.#volume });
    this.#player = new AudioWorkletNode(context, "rustnes-player", {
      numberOfInputs: 0,
      outputChannelCount: [1],
      processorOptions: { target: TARGET },
    });
    this.#player.port.onmessage = ({ data }: MessageEvent<number>) => this.onLevel(data, TARGET);
    this.#player.connect(this.#gain).connect(context.destination);
  }

  get playing(): boolean {
    return this.#player !== null && this.#context?.state === "running";
  }

  /** 0 to 1; squared, because loudness is not linear in amplitude. */
  setVolume(volume: number): void {
    this.#volume = volume * volume;
    if (this.#context) this.#gain?.gain.setTargetAtTime(this.#volume, this.#context.currentTime, 0.01);
  }

  play(samples: Float32Array<ArrayBuffer>): void {
    this.#player?.port.postMessage(samples, [samples.buffer]);
  }
}
