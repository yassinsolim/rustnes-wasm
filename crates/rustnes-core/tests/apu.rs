mod common;

use common::{IRQ_COUNT, Machine, Rom};
use rustnes_core::apu::{CPU_HZ, SAMPLE_RATE};

fn silent() -> Machine {
    let mut machine = Rom::new(0, 2, 0).boot();
    machine.write(0x4017, 0x40);
    machine
}

fn listen(machine: &mut Machine, frames: usize) -> Vec<f32> {
    let mut samples = Vec::new();
    machine.nes.bus.apu.clear_samples();
    for _ in 0..frames {
        machine.frames(1);
        samples.extend(machine.nes.bus.apu.samples());
        machine.nes.bus.apu.clear_samples();
    }
    samples
}

/// Largest minus smallest sample.
fn swing(samples: &[f32]) -> f32 {
    let (low, high) = samples
        .iter()
        .fold((f32::MAX, f32::MIN), |(l, h), &s| (l.min(s), h.max(s)));
    high - low
}

/// Rising zero crossings per second after removing the mean.
fn pitch(samples: &[f32]) -> f32 {
    let mean = samples.iter().sum::<f32>() / samples.len() as f32;
    let rises = samples.windows(2).filter(|w| w[0] < mean && w[1] >= mean);
    rises.count() as f32 * SAMPLE_RATE as f32 / samples.len() as f32
}

fn close(a: f32, b: f32, tolerance: f32) {
    assert!((a - b).abs() <= tolerance, "{a} is not near {b}");
}

/// Plays pulse 1 at a constant volume of 15.
fn pulse(machine: &mut Machine, duty: u8, period: u16) {
    machine.write(0x4015, 0x01);
    machine.write(0x4000, duty << 6 | 0x3f);
    machine.write(0x4001, 0x08);
    machine.write(0x4002, period as u8);
    machine.write(0x4003, (period >> 8) as u8);
}

#[test]
fn silence_is_flat_and_samples_come_at_44_1_khz() {
    let mut machine = silent();
    machine.frames(60);
    let samples = listen(&mut machine, 60);
    assert!(swing(&samples) < 1e-3);
    close(samples.len() as f32, 60.0 * 44_100.0 / 60.0988, 2.0);
}

#[test]
fn pulse_pitch_follows_the_timer() {
    let mut machine = silent();
    for period in [253, 507] {
        pulse(&mut machine, 2, period);
        listen(&mut machine, 20);
        let samples = listen(&mut machine, 60);
        assert!(swing(&samples) > 0.05);
        let expected = CPU_HZ as f32 / (16.0 * f32::from(period + 1));
        close(pitch(&samples), expected, 2.0);
    }
}

#[test]
fn pulse_duty_sets_the_share_of_high_samples() {
    for (duty, share) in [(0, 0.125), (1, 0.25), (2, 0.5), (3, 0.75)] {
        let mut machine = silent();
        pulse(&mut machine, duty, 1000);
        listen(&mut machine, 30);
        let samples = listen(&mut machine, 60);
        let (low, high) = samples
            .iter()
            .fold((f32::MAX, f32::MIN), |(l, h), &s| (l.min(s), h.max(s)));
        let count = samples.iter().filter(|&&s| s > (low + high) / 2.0).count();
        close(count as f32 / samples.len() as f32, share, 0.03);
    }
}

#[test]
fn the_triangle_sounds_an_octave_below_a_pulse() {
    let mut machine = silent();
    machine.write(0x4015, 0x04);
    machine.write(0x4008, 0xff);
    machine.write(0x400a, 253);
    machine.write(0x400b, 0);
    listen(&mut machine, 20);
    let samples = listen(&mut machine, 60);
    assert!(swing(&samples) > 0.05);
    close(pitch(&samples), CPU_HZ as f32 / (32.0 * 254.0), 2.0);
}

#[test]
fn the_linear_counter_stops_the_triangle() {
    let mut machine = silent();
    machine.write(0x4017, 0x00);
    machine.write(0x4015, 0x04);
    machine.write(0x4008, 20); // 20 quarter frames, about 5 frames
    machine.write(0x400a, 253);
    machine.write(0x400b, 0x08);
    machine.frames(3);
    assert_eq!(machine.nes.bus.apu.levels()[2], 15);
    machine.frames(4);
    assert_eq!(machine.nes.bus.apu.levels()[2], 0);
}

/// Distinct sample values, a measure of irregularity.
fn repeats_after(samples: &[f32], lag: usize) -> bool {
    samples
        .iter()
        .zip(&samples[lag..])
        .all(|(a, b)| (a - b).abs() < 0.05)
}

#[test]
fn noise_is_irregular_and_its_short_mode_repeats() {
    let mut noise = [0x07, 0x87].map(|mode| {
        let mut machine = silent();
        machine.write(0x4015, 0x08);
        machine.write(0x400c, 0x3f);
        machine.write(0x400e, mode);
        machine.write(0x400f, 0);
        machine.frames(20);
        listen(&mut machine, 20)
    });
    let period = 160.0 * 93.0 * SAMPLE_RATE as f32 / CPU_HZ as f32;
    let [long, short] = &mut noise;
    assert!(swing(long) > 0.05 && swing(short) > 0.05);
    assert!(!repeats_after(long, period.round() as usize));
    // The pattern of 93 steps has a distinct and much lower pitch content.
    let energy = |s: &[f32]| {
        let lag = period.round() as usize;
        let pairs = s.iter().zip(&s[lag..]);
        let difference: f32 = pairs.map(|(a, b)| (a - b).powi(2)).sum();
        let mean = s.iter().sum::<f32>() / s.len() as f32;
        let power: f32 = s.iter().map(|a| (a - mean).powi(2)).sum();
        difference / power
    };
    assert!(energy(short) < energy(long) / 3.0);
}

#[test]
fn length_counters_end_notes_unless_halted() {
    let mut machine = silent();
    machine.write(0x4017, 0x00);
    machine.write(0x4015, 0x03);
    machine.write(0x4000, 0x1f);
    machine.write(0x4004, 0x3f);
    machine.write(0x4002, 200);
    machine.write(0x4006, 200);
    machine.write(0x4003, 0x18); // length 2
    machine.write(0x4007, 0x18);
    assert_eq!(machine.read(0x4015) & 0x0f, 3);
    machine.frames(3);
    assert_eq!(machine.read(0x4015) & 0x0f, 2);
    machine.write(0x4015, 0);
    assert_eq!(machine.read(0x4015) & 0x0f, 0);
}

#[test]
fn envelopes_decay_and_loop() {
    let mut machine = silent();
    machine.write(0x4017, 0x00);
    machine.write(0x4015, 0x01);
    machine.write(0x4000, 0x00); // one step per quarter frame
    machine.write(0x4002, 200);
    machine.write(0x4003, 0x08);
    machine.frames(1);
    let early = machine.nes.bus.apu.levels()[0];
    assert!(early >= 11, "level {early}");
    machine.frames(5);
    assert_eq!(machine.nes.bus.apu.levels()[0], 0);

    machine.write(0x4000, 0x20);
    machine.write(0x4003, 0x08);
    let mut levels = Vec::new();
    for _ in 0..12 {
        machine.frames(1);
        levels.push(machine.nes.bus.apu.levels()[0]);
    }
    assert!(levels.windows(2).any(|w| w[1] > w[0]), "{levels:?}");
}

#[test]
fn sweeps_bend_the_pitch_and_mute_at_the_limit() {
    let mut machine = silent();
    machine.write(0x4017, 0x00);
    pulse(&mut machine, 2, 400);
    machine.write(0x4001, 0x93); // up by 1/8 every second half frame
    machine.write(0x4003, 0x01);
    let first = pitch(&listen(&mut machine, 4));
    let later = pitch(&listen(&mut machine, 4));
    assert!(later < first * 0.9, "{first} then {later}");
    machine.frames(30);
    assert_eq!(machine.nes.bus.apu.levels()[0], 0);

    // A period below 8 is silent too.
    pulse(&mut machine, 2, 7);
    assert_eq!(machine.nes.bus.apu.levels()[0], 0);
    pulse(&mut machine, 2, 8);
    assert_eq!(machine.nes.bus.apu.levels()[0], 15);
}

#[test]
fn only_the_four_step_sequence_interrupts() {
    for (mode, flag) in [(0x00, 0x40), (0x80, 0), (0x40, 0)] {
        let mut machine = Rom::new(0, 2, 0).boot();
        machine.write(0x4017, 0x40);
        machine.write(0x4017, mode);
        machine.frames(2);
        assert_eq!(machine.read(0x4015) & 0x40, flag, "mode {mode:02x}");
        assert_eq!(machine.read(0x4015) & 0x40, 0, "reading clears it");
    }
}

#[test]
fn the_five_step_sequence_clocks_lengths_at_once() {
    let mut machine = silent();
    machine.write(0x4015, 0x01);
    machine.write(0x4003, 0x18);
    machine.write(0x4017, 0xc0);
    machine.read(0x4015);
    machine.write(0x4017, 0xc0);
    machine.read(0x4015);
    assert_eq!(machine.read(0x4015) & 1, 0);
}

#[test]
fn the_sample_channel_plays_from_rom_and_interrupts_at_the_end() {
    let mut machine = Rom::new(0, 2, 0).code(0xc000, &[0xff; 17]).boot();
    machine.write(0x4017, 0x40);
    machine.write(0x4010, 0x8f); // interrupt, fastest rate
    machine.write(0x4011, 20);
    machine.write(0x4012, 0x00);
    machine.write(0x4013, 0x01); // 17 bytes
    machine.write(0x4015, 0x10);
    assert_eq!(machine.read(0x4015) & 0x90, 0x10);
    machine.frames(1);
    assert_eq!(machine.read(0x4015) & 0x90, 0x80);
    assert_eq!(machine.read(0x4015) & 0x90, 0x80, "reading keeps it");
    machine.allow_irq();
    machine.frames(1);
    assert!(machine.peek(IRQ_COUNT) > 0);
    machine.write(0x4015, 0);
    assert_eq!(machine.read(0x4015) & 0x90, 0);
    // 136 rising bits stop just below the top.
    assert!(machine.nes.bus.apu.levels()[4] >= 126);
}

#[test]
fn channels_mix_non_linearly() {
    let loudness = |enable| {
        let mut machine = silent();
        machine.write(0x4015, enable);
        for base in [0x4000, 0x4004] {
            machine.write(base, 0xbf);
            machine.write(base + 1, 0x08);
            machine.write(base + 2, 200);
            machine.write(base + 3, 0);
        }
        machine.frames(20);
        swing(&listen(&mut machine, 20))
    };
    let (one, two) = (loudness(1), loudness(3));
    assert!(two > one * 1.3 && two < one * 1.95, "{one} and {two}");
}
