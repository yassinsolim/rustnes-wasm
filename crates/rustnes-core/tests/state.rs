mod common;

use common::{Machine, Rom};
use rustnes_core::debug::{
    NAMETABLES_HEIGHT, NAMETABLES_WIDTH, PATTERNS_HEIGHT, PATTERNS_WIDTH, render_nametables,
    render_patterns, sprites,
};
use rustnes_core::disasm::disassemble;
use rustnes_core::{Rewind, StateError, palette};

/// A program that changes memory, sound and picture all the time.
fn busy(mapper: u8) -> Machine {
    let mut rom = Rom::new(mapper, 2, 0);
    // loop: INC $20; LDA $20; STA $4002; STA $2005; STA $0300,X; INX; JMP loop
    let code = [
        0xe6, 0x20, 0xa5, 0x20, 0x8d, 0x02, 0x40, 0x8d, 0x05, 0x20, 0x9d, 0x00, 0x03, 0xe8, 0x4c,
        0x00, 0xe1,
    ];
    rom.prg[0x6100..][..code.len()].copy_from_slice(&code);
    let mut machine = rom.boot();
    machine.write(0x4015, 0x0f);
    machine.write(0x4000, 0xbf);
    machine.write(0x4003, 0);
    machine.vram_write(0x0000, &[0x5a; 64]);
    machine.vram_write(0x3f00, &[0x0f, 0x11, 0x22, 0x33]);
    machine.write(0x2001, 0x1e);
    machine.write(0x2000, 0x80);
    machine.nes.cpu.pc = 0xe100;
    machine
}

#[test]
fn a_restored_state_continues_exactly_like_the_original() {
    for mapper in 0..=4 {
        let mut machine = busy(mapper);
        machine.frames(5);
        for _ in 0..37 {
            machine.nes.step(); // not at a frame border
        }
        let saved = machine.nes.save_state();
        machine.frames(10);
        let expected = machine.nes.save_state();

        let mut other = busy(mapper);
        other.nes.load_state(&saved).unwrap();
        assert!(other.nes.save_state() == saved, "mapper {mapper}");
        other.frames(10);
        assert!(other.nes.save_state() == expected, "mapper {mapper}");
    }
}

#[test]
fn bank_registers_are_part_of_the_state() {
    let mut machine = Rom::new(2, 8, 0).boot();
    machine.write(0x8000, 3);
    let saved = machine.nes.save_state();
    machine.write(0x8000, 5);
    machine.nes.load_state(&saved).unwrap();
    assert_eq!(machine.peek(0x8000), 6);
}

#[test]
fn damaged_states_are_rejected_and_change_nothing() {
    let mut machine = busy(0);
    machine.frames(3);
    let good = machine.nes.save_state();
    machine.frames(1);
    let now = machine.nes.save_state();
    let mut flipped = good.clone();
    flipped[500] ^= 1;
    for bad in [&[][..], &good[..good.len() - 1], &flipped] {
        assert_eq!(machine.nes.load_state(bad), Err(StateError::Invalid));
    }
    assert!(machine.nes.save_state() == now);
}

#[test]
fn states_of_another_cartridge_are_rejected() {
    let state = Rom::new(0, 1, 0).boot().nes.save_state();
    let mut other = Rom::new(0, 2, 0).boot();
    assert_eq!(other.nes.load_state(&state), Err(StateError::WrongRom));
}

#[test]
fn rewind_returns_to_every_recorded_frame() {
    let mut machine = busy(0);
    let mut rewind = Rewind::default();
    let mut history = Vec::new();
    for _ in 0..50 {
        machine.frames(1);
        rewind.record(&mut machine.nes);
        history.push(machine.nes.save_state());
    }
    machine.frames(1); // one frame that was not recorded
    history.pop();
    while let Some(expected) = history.pop() {
        assert!(rewind.step_back(&mut machine.nes));
        assert!(machine.nes.save_state() == expected);
    }
    assert!(!rewind.step_back(&mut machine.nes));
}

#[test]
fn rewind_keeps_ten_seconds() {
    let mut machine = busy(0);
    let mut rewind = Rewind::default();
    for _ in 0..700 {
        machine.frames(1);
        rewind.record(&mut machine.nes);
    }
    assert!((600..=601).contains(&rewind.len()));
    rewind.clear();
    assert!(rewind.is_empty());
}

// --------------------------------------------------------------- debugger

#[test]
fn disassembles_every_addressing_mode() {
    for (bytes, text) in [
        (&[0xea][..], "NOP"),
        (&[0x0a], "ASL A"),
        (&[0xa9, 0x0f], "LDA #$0F"),
        (&[0xa5, 0x0f], "LDA $0F"),
        (&[0xb5, 0x0f], "LDA $0F,X"),
        (&[0xb6, 0x0f], "LDX $0F,Y"),
        (&[0x8d, 0x00, 0x20], "STA $2000"),
        (&[0x9d, 0x00, 0x20], "STA $2000,X"),
        (&[0x99, 0x00, 0x20], "STA $2000,Y"),
        (&[0x6c, 0xff, 0x02], "JMP ($02FF)"),
        (&[0xa1, 0x0f], "LDA ($0F,X)"),
        (&[0xb1, 0x0f], "LDA ($0F),Y"),
        (&[0xd0, 0xfe], "BNE $C000"),
        (&[0x10, 0x10], "BPL $C012"),
        (&[0xa7, 0x0f], "*LAX $0F"),
    ] {
        let line = disassemble(0xc000, |addr| {
            bytes.get(usize::from(addr - 0xc000)).copied().unwrap_or(0)
        });
        assert_eq!(line.text, text);
        assert_eq!(usize::from(line.len), bytes.len());
    }
}

#[test]
fn the_listing_starts_at_the_program_counter_and_reads_nothing_twice() {
    let mut machine = busy(0);
    machine.frames(1);
    let before = machine.nes.save_state();
    let lines = machine.nes.disassemble(5);
    assert_eq!(lines[0].address, machine.nes.cpu.pc);
    for pair in lines.windows(2) {
        let next = pair[0].address + u16::from(pair[0].len);
        assert_eq!(pair[1].address, next);
    }
    assert!(machine.nes.save_state() == before);
}

#[test]
fn pattern_tables_are_drawn_side_by_side_in_the_chosen_palette() {
    let mut machine = Rom::new(0, 1, 0).boot();
    machine.vram_write(0x0010, &[0x80]); // tile 1, dot 0: colour 1
    machine.vram_write(0x1000 + 17 * 16 + 8, &[0x01]); // table 1, tile $11
    machine.vram_write(0x3f00, &[0x0f, 0x21, 0x22, 0x23]);
    machine.vram_write(0x3f11, &[0x31, 0x32, 0x33]);
    let mut out = vec![0; PATTERNS_WIDTH * PATTERNS_HEIGHT * 4];
    let mut dot = |palette, x: usize, y: usize| {
        render_patterns(&machine.nes, palette, &mut out);
        out[(y * PATTERNS_WIDTH + x) * 4..][..4].to_vec()
    };
    assert_eq!(dot(0, 8, 0), palette::rgba(0x21, 0));
    assert_eq!(dot(0, 128 + 15, 8), palette::rgba(0x22, 0));
    assert_eq!(dot(4, 8, 0), palette::rgba(0x31, 0));
    assert_eq!(dot(4, 9, 0), palette::rgba(0x0f, 0));
}

#[test]
fn nametables_are_drawn_in_their_places() {
    let mut machine = Rom::new(0, 1, 0).flags(1).boot();
    machine.vram_write(0x0010, &[0xff; 8]);
    machine.vram_write(0x3f00, &[0x0f]);
    machine.vram_write(0x3f0d, &[0x2a]);
    machine.vram_write(0x2400 + 32 * 29 + 31, &[1]);
    machine.vram_write(0x27ff, &[0x0c]); // the last tiles use palette 3
    let mut out = vec![0; NAMETABLES_WIDTH * NAMETABLES_HEIGHT * 4];
    render_nametables(&machine.nes, &mut out);
    let dot = |x: usize, y: usize| out[(y * NAMETABLES_WIDTH + x) * 4..][..4].to_vec();
    assert_eq!(dot(511, 239), palette::rgba(0x2a, 0));
    assert_eq!(dot(511, 479), palette::rgba(0x2a, 0), "mirrored below");
    assert_eq!(dot(255, 239), palette::rgba(0x0f, 0));
}

#[test]
fn the_sprite_table_shows_oam() {
    let mut machine = Rom::new(0, 1, 0).boot();
    machine.oam_write(63, [1, 2, 0x43, 4]);
    let last = sprites(&machine.nes)[63];
    assert_eq!(
        (last.index, last.y, last.tile, last.attributes, last.x),
        (63, 1, 2, 0x43, 4)
    );
}
