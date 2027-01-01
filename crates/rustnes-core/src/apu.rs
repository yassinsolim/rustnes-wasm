//! 2A03 sound: two pulse channels, triangle, noise and sample playback.

use crate::state::StateIo;

pub const CPU_HZ: u32 = 1_789_773;
pub const SAMPLE_RATE: u32 = 44_100;
/// Samples kept when nobody collects them: a quarter of a second.
const MAX_BUFFERED: usize = SAMPLE_RATE as usize / 4;

const LENGTHS: [u8; 32] = [
    10, 254, 20, 2, 40, 4, 80, 6, 160, 8, 60, 10, 14, 12, 26, 14, 12, 16, 24, 18, 48, 20, 96, 22,
    192, 24, 72, 26, 16, 28, 32, 30,
];
const DUTIES: [u8; 4] = [0b0100_0000, 0b0110_0000, 0b0111_1000, 0b1001_1111];
const NOISE_PERIODS: [u16; 16] = [
    4, 8, 16, 32, 64, 96, 128, 160, 202, 254, 380, 508, 762, 1016, 2034, 4068,
];
const SAMPLE_PERIODS: [u16; 16] = [
    428, 380, 340, 320, 286, 254, 226, 214, 190, 160, 142, 128, 106, 84, 72, 54,
];

/// The DAC's non-linear response, by the sum of both pulse levels.
static PULSE_MIX: [f32; 31] = {
    let mut table = [0.0; 31];
    let mut n = 1;
    while n < table.len() {
        table[n] = 95.52 / (8128.0 / n as f32 + 100.0);
        n += 1;
    }
    table
};
/// The same for 3 × triangle + 2 × noise + sample level.
static OTHER_MIX: [f32; 203] = {
    let mut table = [0.0; 203];
    let mut n = 1;
    while n < table.len() {
        table[n] = 163.67 / (24329.0 / n as f32 + 100.0);
        n += 1;
    }
    table
};

#[derive(Debug, Clone, Default)]
struct Envelope {
    start: bool,
    /// Bits 0-3 volume or period, 4 constant volume, 5 loop.
    control: u8,
    divider: u8,
    decay: u8,
}

impl Envelope {
    fn clock(&mut self) {
        if std::mem::take(&mut self.start) {
            self.decay = 15;
            self.divider = self.control & 15;
        } else if self.divider > 0 {
            self.divider -= 1;
        } else {
            self.divider = self.control & 15;
            if self.decay > 0 {
                self.decay -= 1;
            } else if self.control & 0x20 != 0 {
                self.decay = 15;
            }
        }
    }

    fn level(&self) -> u8 {
        if self.control & 0x10 != 0 {
            self.control & 15
        } else {
            self.decay
        }
    }

    fn state(&mut self, io: &mut dyn StateIo) {
        io.bool(&mut self.start);
        io.u8(&mut self.control);
        io.u8(&mut self.divider);
        io.u8(&mut self.decay);
        self.decay &= 15;
    }
}

/// Silences a channel after a time.
#[derive(Debug, Clone, Default)]
struct Length {
    enabled: bool,
    halt: bool,
    count: u8,
    // Writes take effect after the frame counter's clock in the next cycle.
    next_halt: bool,
    reload: u8,
    count_at_write: u8,
}

impl Length {
    fn load(&mut self, value: u8) {
        if self.enabled {
            self.reload = LENGTHS[usize::from(value >> 3)];
            self.count_at_write = self.count;
        }
    }

    fn settle(&mut self) {
        self.halt = self.next_halt;
        if self.reload > 0 {
            // A clock at the same moment wins over the reload.
            if self.count == self.count_at_write {
                self.count = self.reload;
            }
            self.reload = 0;
        }
    }

    fn clock(&mut self) {
        if !self.halt {
            self.count = self.count.saturating_sub(1);
        }
    }

    fn enable(&mut self, on: bool) {
        self.enabled = on;
        if !on {
            self.count = 0;
            self.reload = 0;
        }
    }

    fn state(&mut self, io: &mut dyn StateIo) {
        io.bool(&mut self.enabled);
        io.bool(&mut self.halt);
        io.u8(&mut self.count);
        io.bool(&mut self.next_halt);
        io.u8(&mut self.reload);
        io.u8(&mut self.count_at_write);
    }
}

#[derive(Debug, Clone, Default)]
struct Pulse {
    envelope: Envelope,
    length: Length,
    duty: u8,
    step: u8,
    period: u16,
    timer: u16,
    sweep: u8,
    sweep_divider: u8,
    sweep_reload: bool,
    /// Pulse 1 negates with one's complement, pulse 2 with two's.
    ones_complement: bool,
}

impl Pulse {
    fn write(&mut self, register: u16, value: u8) {
        match register {
            0 => {
                self.duty = value >> 6;
                self.envelope.control = value;
                self.length.next_halt = value & 0x20 != 0;
            }
            1 => {
                self.sweep = value;
                self.sweep_reload = true;
            }
            2 => self.period = self.period & 0x700 | u16::from(value),
            _ => {
                self.period = self.period & 0xff | u16::from(value & 7) << 8;
                self.length.load(value);
                self.step = 0;
                self.envelope.start = true;
            }
        }
    }

    fn tick(&mut self) {
        if self.timer == 0 {
            self.timer = self.period;
            self.step = (self.step + 1) & 7;
        } else {
            self.timer -= 1;
        }
    }

    fn sweep_target(&self) -> u16 {
        let change = self.period >> (self.sweep & 7);
        if self.sweep & 0x08 == 0 {
            self.period + change
        } else {
            self.period
                .saturating_sub(change + u16::from(self.ones_complement))
        }
    }

    fn muted(&self) -> bool {
        self.period < 8 || self.sweep_target() > 0x7ff
    }

    fn clock_sweep(&mut self) {
        if self.sweep_divider == 0 && self.sweep & 0x80 != 0 && self.sweep & 7 != 0 && !self.muted()
        {
            self.period = self.sweep_target();
        }
        if self.sweep_divider == 0 || self.sweep_reload {
            self.sweep_divider = self.sweep >> 4 & 7;
            self.sweep_reload = false;
        } else {
            self.sweep_divider -= 1;
        }
    }

    fn level(&self) -> u8 {
        let high = DUTIES[usize::from(self.duty)] << self.step & 0x80 != 0;
        if high && self.length.count > 0 && !self.muted() {
            self.envelope.level()
        } else {
            0
        }
    }

    fn state(&mut self, io: &mut dyn StateIo) {
        self.envelope.state(io);
        self.length.state(io);
        io.u8(&mut self.duty);
        io.u8(&mut self.step);
        io.u16(&mut self.period);
        io.u16(&mut self.timer);
        io.u8(&mut self.sweep);
        io.u8(&mut self.sweep_divider);
        io.bool(&mut self.sweep_reload);
        self.duty &= 3;
        self.step &= 7;
        self.period &= 0x7ff;
    }
}

#[derive(Debug, Clone, Default)]
struct Triangle {
    length: Length,
    linear_load: u8,
    linear: u8,
    linear_reload: bool,
    period: u16,
    timer: u16,
    step: u8,
}

impl Triangle {
    fn write(&mut self, register: u16, value: u8) {
        match register {
            0 => {
                self.length.next_halt = value & 0x80 != 0;
                self.linear_load = value & 0x7f;
            }
            2 => self.period = self.period & 0x700 | u16::from(value),
            3 => {
                self.period = self.period & 0xff | u16::from(value & 7) << 8;
                self.length.load(value);
                self.linear_reload = true;
            }
            _ => {}
        }
    }

    fn tick(&mut self) {
        if self.timer > 0 {
            self.timer -= 1;
            return;
        }
        self.timer = self.period;
        // Periods below 2 are ultrasonic; holding still avoids a hiss.
        if self.length.count > 0 && self.linear > 0 && self.period >= 2 {
            self.step = (self.step + 1) & 31;
        }
    }

    fn clock_linear(&mut self) {
        if self.linear_reload {
            self.linear = self.linear_load;
        } else {
            self.linear = self.linear.saturating_sub(1);
        }
        if !self.length.halt {
            self.linear_reload = false;
        }
    }

    fn level(&self) -> u8 {
        if self.step < 16 {
            15 - self.step
        } else {
            self.step - 16
        }
    }

    fn sounding(&self) -> bool {
        self.length.count > 0 && self.linear > 0 && self.period >= 2
    }

    fn state(&mut self, io: &mut dyn StateIo) {
        self.length.state(io);
        io.u8(&mut self.linear_load);
        io.u8(&mut self.linear);
        io.bool(&mut self.linear_reload);
        io.u16(&mut self.period);
        io.u16(&mut self.timer);
        io.u8(&mut self.step);
        self.step &= 31;
    }
}

#[derive(Debug, Clone)]
struct Noise {
    envelope: Envelope,
    length: Length,
    short: bool,
    period: u8,
    timer: u16,
    shift: u16,
}

impl Noise {
    fn write(&mut self, register: u16, value: u8) {
        match register {
            0 => {
                self.envelope.control = value;
                self.length.next_halt = value & 0x20 != 0;
            }
            2 => {
                self.short = value & 0x80 != 0;
                self.period = value & 15;
            }
            3 => {
                self.length.load(value);
                self.envelope.start = true;
            }
            _ => {}
        }
    }

    fn tick(&mut self) {
        if self.timer > 0 {
            self.timer -= 1;
            return;
        }
        self.timer = NOISE_PERIODS[usize::from(self.period)] - 1;
        let tap = if self.short { 6 } else { 1 };
        let feedback = (self.shift ^ self.shift >> tap) & 1;
        self.shift = self.shift >> 1 | feedback << 14;
    }

    fn level(&self) -> u8 {
        if self.shift & 1 == 0 && self.length.count > 0 {
            self.envelope.level()
        } else {
            0
        }
    }

    fn state(&mut self, io: &mut dyn StateIo) {
        self.envelope.state(io);
        self.length.state(io);
        io.bool(&mut self.short);
        io.u8(&mut self.period);
        io.u16(&mut self.timer);
        io.u16(&mut self.shift);
        self.period &= 15;
    }
}

/// Delta modulation channel: plays 1-bit samples that it reads from memory.
#[derive(Debug, Clone, Default)]
pub(crate) struct Dmc {
    irq_enabled: bool,
    irq: bool,
    looping: bool,
    rate: u8,
    timer: u16,
    level: u8,
    start: u8,
    size: u8,
    address: u16,
    remaining: u16,
    buffer: u8,
    buffer_full: bool,
    requested: bool,
    /// Cycles until a start through $4015 may read memory.
    start_delay: u8,
    shift: u8,
    bits: u8,
    silent: bool,
}

impl Dmc {
    fn write(&mut self, register: u16, value: u8) {
        match register {
            0 => {
                self.irq_enabled = value & 0x80 != 0;
                self.looping = value & 0x40 != 0;
                self.rate = value & 15;
                self.irq &= self.irq_enabled;
            }
            1 => self.level = value & 0x7f,
            2 => self.start = value,
            _ => self.size = value,
        }
    }

    fn restart(&mut self) {
        self.address = 0xc000 | u16::from(self.start) << 6;
        self.remaining = u16::from(self.size) << 4 | 1;
    }

    fn enable(&mut self, on: bool, even_cycle: bool) {
        self.irq = false;
        if !on {
            self.remaining = 0;
        } else if self.remaining == 0 {
            self.restart();
            self.start_delay = if even_cycle { 1 } else { 2 };
        }
    }

    /// Whether the channel newly needs a byte from memory.
    pub fn take_request(&mut self) -> bool {
        if self.start_delay > 0 {
            self.start_delay -= 1;
            return false;
        }
        let request = !self.buffer_full && self.remaining > 0 && !self.requested;
        self.requested |= request;
        request
    }

    pub fn address(&self) -> u16 {
        self.address
    }

    /// Delivers the byte read at [`Self::address`].
    pub fn feed(&mut self, value: u8) {
        self.requested = false;
        // Playback may have been switched off while the request waited.
        if self.remaining == 0 {
            return;
        }
        self.buffer = value;
        self.buffer_full = true;
        self.address = self.address.wrapping_add(1) | 0x8000;
        self.remaining -= 1;
        if self.remaining == 0 {
            if self.looping {
                self.restart();
            } else if self.irq_enabled {
                self.irq = true;
            }
        }
    }

    fn tick(&mut self) {
        if self.timer > 0 {
            self.timer -= 1;
            return;
        }
        self.timer = SAMPLE_PERIODS[usize::from(self.rate)] - 1;
        if !self.silent {
            if self.shift & 1 != 0 {
                if self.level <= 125 {
                    self.level += 2;
                }
            } else if self.level >= 2 {
                self.level -= 2;
            }
        }
        self.shift >>= 1;
        if self.bits > 1 {
            self.bits -= 1;
            return;
        }
        self.bits = 8;
        self.silent = !self.buffer_full;
        if self.buffer_full {
            self.shift = self.buffer;
            self.buffer_full = false;
        }
    }

    fn state(&mut self, io: &mut dyn StateIo) {
        for flag in [
            &mut self.irq_enabled,
            &mut self.irq,
            &mut self.looping,
            &mut self.buffer_full,
            &mut self.requested,
            &mut self.silent,
        ] {
            io.bool(flag);
        }
        for byte in [
            &mut self.rate,
            &mut self.level,
            &mut self.start,
            &mut self.size,
            &mut self.start_delay,
            &mut self.buffer,
            &mut self.shift,
            &mut self.bits,
        ] {
            io.u8(byte);
        }
        io.u16(&mut self.timer);
        io.u16(&mut self.address);
        io.u16(&mut self.remaining);
        self.rate &= 15;
        self.level &= 0x7f;
    }
}

/// Averages the output down to the sample rate and shapes it like the
/// console's output stage.
#[derive(Debug, Clone, Default)]
struct Resampler {
    sum: f32,
    count: u32,
    phase: u32,
    high_pass: f32,
    low_pass: f32,
}

impl Resampler {
    fn push(&mut self, level: f32) -> Option<f32> {
        // First-order filters at 90 Hz and 14 kHz: 2πf / sample rate.
        const HIGH_PASS: f32 = 0.0128;
        const LOW_PASS: f32 = 0.865;
        self.sum += level;
        self.count += 1;
        self.phase += SAMPLE_RATE;
        if self.phase < CPU_HZ {
            return None;
        }
        self.phase -= CPU_HZ;
        let sample = self.sum / self.count as f32;
        self.sum = 0.0;
        self.count = 0;
        self.high_pass += (sample - self.high_pass) * HIGH_PASS;
        self.low_pass += (sample - self.high_pass - self.low_pass) * LOW_PASS;
        Some(self.low_pass)
    }

    fn state(&mut self, io: &mut dyn StateIo) {
        io.f32(&mut self.sum);
        io.u32(&mut self.count);
        io.u32(&mut self.phase);
        io.f32(&mut self.high_pass);
        io.f32(&mut self.low_pass);
        self.count = self.count.min(64);
        self.phase = self.phase.min(CPU_HZ);
    }
}

pub struct Apu {
    pulse1: Pulse,
    pulse2: Pulse,
    triangle: Triangle,
    noise: Noise,
    pub(crate) dmc: Dmc,
    five_steps: bool,
    irq_disabled: bool,
    frame_irq: bool,
    frame_cycle: u32,
    /// Cycles until a $4017 write takes effect.
    frame_reset: u8,
    resampler: Resampler,
    samples: Vec<f32>,
}

impl Apu {
    pub(crate) fn new() -> Self {
        Self {
            pulse1: Pulse {
                ones_complement: true,
                ..Pulse::default()
            },
            pulse2: Pulse::default(),
            triangle: Triangle::default(),
            noise: Noise {
                envelope: Envelope::default(),
                length: Length::default(),
                short: false,
                period: 0,
                timer: 0,
                shift: 1,
            },
            dmc: Dmc {
                bits: 8,
                silent: true,
                ..Dmc::default()
            },
            five_steps: false,
            irq_disabled: false,
            frame_irq: false,
            frame_cycle: 0,
            frame_reset: 0,
            resampler: Resampler::default(),
            samples: Vec::with_capacity(MAX_BUFFERED),
        }
    }

    pub(crate) fn reset(&mut self) {
        self.write(0x4015, 0, false);
        self.frame_irq = false;
        self.dmc.requested = false;
        self.frame_cycle = 0;
        self.frame_reset = 0;
    }

    /// Mono samples at [`SAMPLE_RATE`], collected since the last clear.
    pub fn samples(&self) -> &[f32] {
        &self.samples
    }

    pub fn clear_samples(&mut self) {
        self.samples.clear();
    }

    /// Loudness of pulse 1, pulse 2, triangle, noise (0 to 15) and the sample
    /// channel (0 to 127), for meters.
    pub fn levels(&self) -> [u8; 5] {
        let envelope = |on: bool, envelope: &Envelope| if on { envelope.level() } else { 0 };
        let pulse = |p: &Pulse| envelope(p.length.count > 0 && !p.muted(), &p.envelope);
        [
            pulse(&self.pulse1),
            pulse(&self.pulse2),
            if self.triangle.sounding() { 15 } else { 0 },
            envelope(self.noise.length.count > 0, &self.noise.envelope),
            self.dmc.level,
        ]
    }

    pub(crate) fn irq_line(&self) -> bool {
        self.frame_irq || self.dmc.irq
    }

    pub(crate) fn read_status(&mut self) -> u8 {
        let status = u8::from(self.pulse1.length.count > 0)
            | u8::from(self.pulse2.length.count > 0) << 1
            | u8::from(self.triangle.length.count > 0) << 2
            | u8::from(self.noise.length.count > 0) << 3
            | u8::from(self.dmc.remaining > 0) << 4
            | u8::from(self.frame_irq) << 6
            | u8::from(self.dmc.irq) << 7;
        self.frame_irq = false;
        status
    }

    pub(crate) fn write(&mut self, addr: u16, value: u8, even_cycle: bool) {
        let register = addr & 3;
        match addr {
            0x4000..=0x4003 => self.pulse1.write(register, value),
            0x4004..=0x4007 => self.pulse2.write(register, value),
            0x4008..=0x400b => self.triangle.write(register, value),
            0x400c..=0x400f => self.noise.write(register, value),
            0x4010..=0x4013 => self.dmc.write(register, value),
            0x4015 => {
                self.pulse1.length.enable(value & 0x01 != 0);
                self.pulse2.length.enable(value & 0x02 != 0);
                self.triangle.length.enable(value & 0x04 != 0);
                self.noise.length.enable(value & 0x08 != 0);
                self.dmc.enable(value & 0x10 != 0, even_cycle);
            }
            0x4017 => {
                self.five_steps = value & 0x80 != 0;
                self.irq_disabled = value & 0x40 != 0;
                self.frame_irq &= !self.irq_disabled;
                self.frame_reset = if even_cycle { 3 } else { 4 };
            }
            _ => {}
        }
    }

    pub(crate) fn tick(&mut self, even_cycle: bool) {
        self.tick_frame_counter();
        self.pulse1.length.settle();
        self.pulse2.length.settle();
        self.triangle.length.settle();
        self.noise.length.settle();
        if even_cycle {
            self.pulse1.tick();
            self.pulse2.tick();
        }
        self.triangle.tick();
        self.noise.tick();
        self.dmc.tick();
        let pulses = self.pulse1.level() + self.pulse2.level();
        let others = 3 * self.triangle.level() + 2 * self.noise.level() + self.dmc.level;
        let level = PULSE_MIX[usize::from(pulses)] + OTHER_MIX[usize::from(others)];
        if let Some(sample) = self.resampler.push(level)
            && self.samples.len() < MAX_BUFFERED
        {
            self.samples.push(sample);
        }
    }

    fn tick_frame_counter(&mut self) {
        self.frame_cycle += 1;
        if self.frame_reset > 0 {
            self.frame_reset -= 1;
            if self.frame_reset == 0 {
                self.frame_cycle = 0;
                if self.five_steps {
                    self.clock_quarter();
                    self.clock_half();
                }
                return;
            }
        }
        match (self.five_steps, self.frame_cycle) {
            (_, 7457 | 22371) => self.clock_quarter(),
            (_, 14913) | (false, 29829) | (true, 37281) => {
                self.clock_quarter();
                self.clock_half();
            }
            (false, 29830..) | (true, 37282..) => self.frame_cycle = 0,
            _ => {}
        }
        if !self.five_steps && !self.irq_disabled && matches!(self.frame_cycle, 0 | 29828 | 29829) {
            self.frame_irq = true;
        }
    }

    fn clock_quarter(&mut self) {
        self.pulse1.envelope.clock();
        self.pulse2.envelope.clock();
        self.noise.envelope.clock();
        self.triangle.clock_linear();
    }

    fn clock_half(&mut self) {
        self.pulse1.length.clock();
        self.pulse2.length.clock();
        self.triangle.length.clock();
        self.noise.length.clock();
        self.pulse1.clock_sweep();
        self.pulse2.clock_sweep();
    }

    pub(crate) fn state(&mut self, io: &mut dyn StateIo) {
        self.pulse1.state(io);
        self.pulse2.state(io);
        self.triangle.state(io);
        self.noise.state(io);
        self.dmc.state(io);
        io.bool(&mut self.five_steps);
        io.bool(&mut self.irq_disabled);
        io.bool(&mut self.frame_irq);
        io.u32(&mut self.frame_cycle);
        io.u8(&mut self.frame_reset);
        self.resampler.state(io);
    }
}
