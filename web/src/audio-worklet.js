// Plays mono samples from a ring buffer on the audio thread.

const CAPACITY = 1 << 14;
const REPORT_EVERY = 16; // blocks of 128 samples

class Player extends AudioWorkletProcessor {
  constructor({ processorOptions }) {
    super();
    this.target = processorOptions.target;
    this.ring = new Float32Array(CAPACITY);
    this.read = 0;
    this.length = 0;
    this.waiting = true;
    this.last = 0;
    this.blocks = 0;
    this.port.onmessage = ({ data }) => this.push(data);
  }

  push(samples) {
    for (let i = 0; i < samples.length; i++) {
      this.ring[(this.read + this.length + i) % CAPACITY] = samples[i];
    }
    this.length += samples.length;
    // Too far behind the picture: skip ahead.
    if (this.length > this.target * 3) {
      this.read = (this.read + this.length - this.target) % CAPACITY;
      this.length = this.target;
    }
  }

  process(_inputs, [[out]]) {
    // After running dry, refill first instead of crackling.
    if (this.waiting && this.length >= this.target) this.waiting = false;
    const ready = this.waiting ? 0 : Math.min(out.length, this.length);
    for (let i = 0; i < ready; i++) out[i] = this.ring[(this.read + i) % CAPACITY];
    if (ready > 0) this.last = out[ready - 1];
    // Fade what is left to silence: a sudden stop would click.
    for (let i = ready; i < out.length; i++) out[i] = this.last *= 0.98;
    this.read = (this.read + ready) % CAPACITY;
    this.length -= ready;
    this.waiting ||= this.length === 0;
    if (++this.blocks % REPORT_EVERY === 0) this.port.postMessage(this.length);
    return true;
  }
}

registerProcessor("rustnes-player", Player);
