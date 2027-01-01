mod common;

use common::{IRQ_COUNT, Machine, Rom};
use rustnes_core::{Cartridge, Mirroring, RomError};

const VERTICAL: u8 = 1;
const BATTERY: u8 = 2;
const TRAINER: u8 = 4;
const FOUR_SCREEN: u8 = 8;

/// Numbers of the 8 KiB banks at $8000, $A000, $C000 and $E000.
fn prg(machine: &Machine) -> [u8; 4] {
    [0x8000, 0xa000, 0xc000, 0xe000].map(|addr| machine.peek(addr))
}

/// Numbers of the 1 KiB banks in both pattern tables.
fn chr(machine: &Machine) -> [u8; 8] {
    std::array::from_fn(|i| machine.vram_peek(i as u16 * 0x400))
}

/// Nametables that share memory get the same letter.
fn screens(machine: &mut Machine) -> String {
    for table in (0..4u8).rev() {
        machine.vram_write(0x2000 + u16::from(table) * 0x400, &[table]);
    }
    (0..4)
        .map(|table| char::from(b'A' + machine.vram_peek(0x2000 + table * 0x400)))
        .collect()
}

// --------------------------------------------------------------- the file

#[test]
fn rejects_files_that_are_not_ines() {
    assert_eq!(Cartridge::parse(&[]).err(), Some(RomError::NotInes));
    assert_eq!(Cartridge::parse(b"NES\x1a").err(), Some(RomError::NotInes));
    assert_eq!(
        Cartridge::parse(&[0; 40_000]).err(),
        Some(RomError::NotInes)
    );
}

#[test]
fn rejects_truncated_and_empty_programs() {
    let file = Rom::new(0, 2, 1).file();
    let cut = &file[..file.len() - 1];
    assert_eq!(Cartridge::parse(cut).err(), Some(RomError::Truncated));
    let mut empty = file;
    empty[4] = 0;
    assert_eq!(Cartridge::parse(&empty).err(), Some(RomError::NoProgram));
}

#[test]
fn names_the_unsupported_mapper() {
    let error = Cartridge::parse(&Rom::new(0x45, 2, 1).file()).err();
    assert_eq!(error, Some(RomError::UnsupportedMapper(0x45)));
}

#[test]
fn ignores_the_upper_mapper_digit_of_a_dirty_header() {
    let mut file = Rom::new(1, 2, 1).file();
    file[7..16].copy_from_slice(b"DiskDude!");
    assert_eq!(Cartridge::parse(&file).unwrap().mapper_id(), 1);
}

#[test]
fn reads_sizes_and_flags() {
    let cart = Cartridge::parse(&Rom::new(4, 8, 4).flags(VERTICAL | BATTERY).file()).unwrap();
    assert_eq!((cart.mapper_id(), cart.mapper_name()), (4, "MMC3"));
    assert_eq!((cart.prg_size(), cart.chr_rom_size()), (0x2_0000, 0x8000));
    assert!(cart.has_battery());
}

#[test]
fn a_trainer_lands_at_7000() {
    let rom = Rom::new(0, 1, 1).flags(TRAINER);
    let mut file = rom.file();
    file.splice(16..16, (0..512).map(|i| i as u8 ^ 0x5a));
    let machine = Machine {
        nes: rustnes_core::Nes::new(&file).unwrap(),
    };
    assert_eq!(machine.peek(0x7001), 0x5b);
    assert_eq!(machine.peek(0x71ff), 0xa5);
    assert_eq!(machine.peek(0x8000), 0);
}

#[test]
fn battery_ram_can_be_taken_out_and_put_back() {
    let mut machine = Rom::new(1, 2, 1).flags(BATTERY).boot();
    machine.write(0x6123, 0x42);
    let save = machine.nes.bus.cart.battery_ram().unwrap().to_vec();
    assert_eq!((save.len(), save[0x123]), (0x2000, 0x42));
    let mut other = Rom::new(1, 2, 1).flags(BATTERY).boot();
    assert!(other.nes.bus.cart.load_battery_ram(&save));
    assert_eq!(other.read(0x6123), 0x42);
    assert!(!other.nes.bus.cart.load_battery_ram(&save[1..]));
    assert!(
        Rom::new(1, 2, 1)
            .boot()
            .nes
            .bus
            .cart
            .battery_ram()
            .is_none()
    );
}

#[test]
fn header_mirroring() {
    for (flags, expected) in [(0, "AACC"), (VERTICAL, "ABAB"), (FOUR_SCREEN, "ABCD")] {
        let mut machine = Rom::new(0, 2, 1).flags(flags).boot();
        let seen = screens(&mut machine);
        // The table written last, which is the lowest, leaves its letter.
        assert_eq!(seen, expected);
    }
}

// ---------------------------------------------------------------- mappers

#[test]
fn nrom_repeats_a_16_kib_program_and_ignores_writes() {
    let mut machine = Rom::new(0, 1, 1).boot();
    assert_eq!(prg(&machine), [0, 1, 0, 1]);
    machine.write(0x8000, 0xff);
    assert_eq!(prg(&machine), [0, 1, 0, 1]);
    assert_eq!(prg(&Rom::new(0, 2, 1).boot()), [0, 1, 2, 3]);
}

#[test]
fn graphics_rom_is_read_only_and_graphics_ram_is_not() {
    let mut machine = Rom::new(0, 1, 1).boot();
    machine.vram_write(0x0400, &[0x42]);
    assert_eq!(machine.vram_peek(0x0400), 1);
    let mut machine = Rom::new(0, 1, 0).boot();
    machine.vram_write(0x0400, &[0x42]);
    assert_eq!(machine.vram_peek(0x0400), 0x42);
}

#[test]
fn uxrom_switches_the_lower_half_of_the_program() {
    let mut machine = Rom::new(2, 8, 0).boot();
    assert_eq!(prg(&machine), [0, 1, 14, 15]);
    machine.write(0x8000, 5);
    assert_eq!(prg(&machine), [10, 11, 14, 15]);
    machine.write(0xffff, 13); // bank numbers wrap at the ROM's size
    assert_eq!(prg(&machine), [10, 11, 14, 15]);
}

#[test]
fn cnrom_switches_all_graphics() {
    let mut machine = Rom::new(3, 2, 4).boot();
    assert_eq!(chr(&machine), [0, 1, 2, 3, 4, 5, 6, 7]);
    machine.write(0x8000, 2);
    assert_eq!(chr(&machine), [16, 17, 18, 19, 20, 21, 22, 23]);
    assert_eq!(prg(&machine), [0, 1, 2, 3]);
}

/// Sends a value to an MMC1 register, lowest bit first.
fn mmc1(machine: &mut Machine, addr: u16, value: u8) {
    for bit in 0..5 {
        machine.write(addr, value >> bit & 1);
    }
}

#[test]
fn mmc1_program_modes() {
    let mut machine = Rom::new(1, 8, 2).boot();
    assert_eq!(prg(&machine), [0, 1, 14, 15], "starts with the end fixed");
    mmc1(&mut machine, 0xe000, 5);
    assert_eq!(prg(&machine), [10, 11, 14, 15]);
    mmc1(&mut machine, 0x8000, 0x08);
    assert_eq!(prg(&machine), [0, 1, 10, 11], "start fixed");
    mmc1(&mut machine, 0x8000, 0x00);
    assert_eq!(prg(&machine), [8, 9, 10, 11], "32 KiB");
}

#[test]
fn mmc1_needs_five_writes_and_bit_7_starts_over() {
    let mut machine = Rom::new(1, 8, 2).boot();
    for _ in 0..4 {
        machine.write(0xe000, 1);
    }
    assert_eq!(prg(&machine)[0], 0);
    machine.write(0xe000, 0x80);
    mmc1(&mut machine, 0xe000, 3);
    assert_eq!(prg(&machine)[0], 6);
}

#[test]
fn mmc1_ignores_the_second_write_of_a_read_modify_write() {
    // INC $8001 writes $FF (reset) and then 0 in the next cycle.
    let mut rom = Rom::new(1, 2, 1);
    rom.prg[1] = 0xff;
    rom.prg[0x4001..][..3].copy_from_slice(&[0xee, 0x01, 0x80]);
    let mut machine = rom.boot();
    machine.nes.cpu.pc = 0xc001;
    machine.nes.step();
    machine.nes.cpu.pc = 0xff40;
    // Had the second write counted, these five would be one too many.
    mmc1(&mut machine, 0x8000, 0x0e);
    mmc1(&mut machine, 0xe000, 1);
    assert_eq!(prg(&machine), [2, 3, 2, 3]);
}

#[test]
fn mmc1_graphics_modes() {
    let mut machine = Rom::new(1, 2, 4).boot();
    mmc1(&mut machine, 0xa000, 3);
    mmc1(&mut machine, 0xc000, 6);
    assert_eq!(chr(&machine), [8, 9, 10, 11, 12, 13, 14, 15], "8 KiB");
    mmc1(&mut machine, 0x8000, 0x1c);
    assert_eq!(chr(&machine), [12, 13, 14, 15, 24, 25, 26, 27], "4 KiB");
}

#[test]
fn mmc1_mirroring() {
    let mut machine = Rom::new(1, 2, 1).boot();
    for (control, expected) in [(2, "ABAB"), (3, "AACC"), (0, "AAAA"), (1, "AAAA")] {
        mmc1(&mut machine, 0x8000, 0x0c | control);
        assert_eq!(screens(&mut machine), expected, "control {control}");
    }
    assert_eq!(machine.nes.bus.cart.mirroring(), Mirroring::SingleHigh);
}

#[test]
fn mmc1_can_disable_its_ram() {
    let mut machine = Rom::new(1, 2, 1).boot();
    machine.write(0x6000, 0x42);
    assert_eq!(machine.read(0x6000), 0x42);
    mmc1(&mut machine, 0xe000, 0x10);
    machine.write(0x6000, 0x99);
    assert_ne!(machine.read(0x6000), 0x42);
    mmc1(&mut machine, 0xe000, 0);
    assert_eq!(machine.read(0x6000), 0x42);
}

fn mmc3(machine: &mut Machine, select: u8, bank: u8) {
    machine.write(0x8000, select);
    machine.write(0x8001, bank);
}

#[test]
fn mmc3_program_modes() {
    let mut machine = Rom::new(4, 8, 4).boot();
    mmc3(&mut machine, 6, 3);
    mmc3(&mut machine, 7, 5);
    assert_eq!(prg(&machine), [3, 5, 14, 15]);
    machine.write(0x8000, 0x40);
    assert_eq!(prg(&machine), [14, 5, 3, 15]);
}

#[test]
fn mmc3_graphics_modes() {
    let mut machine = Rom::new(4, 2, 4).boot();
    for (register, bank) in [(0, 9), (1, 12), (2, 20), (3, 21), (4, 22), (5, 23)] {
        mmc3(&mut machine, register, bank);
    }
    assert_eq!(chr(&machine), [8, 9, 12, 13, 20, 21, 22, 23]);
    machine.write(0x8000, 0x80);
    assert_eq!(chr(&machine), [20, 21, 22, 23, 8, 9, 12, 13]);
}

#[test]
fn mmc3_mirroring_and_write_protection() {
    let mut machine = Rom::new(4, 2, 1).boot();
    machine.write(0xa000, 0);
    assert_eq!(screens(&mut machine), "ABAB");
    machine.write(0xa000, 1);
    assert_eq!(screens(&mut machine), "AACC");
    machine.write(0xa001, 0x80);
    machine.write(0x6000, 0x42);
    machine.write(0xa001, 0xc0);
    machine.write(0x6000, 0x99);
    assert_eq!(machine.read(0x6000), 0x42);
}

/// Line on which the interrupt handler starts for a given latch value.
fn mmc3_irq_line(latch: u8) -> u16 {
    let mut machine = Rom::new(4, 2, 1).boot();
    machine.write(0x4017, 0x40); // no interrupts from the APU
    machine.write(0x2000, 0x08); // sprites from $1000, as the counter needs
    machine.write(0x2001, 0x18);
    machine.write(0xc000, latch);
    machine.write(0xc001, 0);
    machine.write(0xe001, 0);
    machine.allow_irq();
    machine.run_until(|nes| nes.cpu.pc == 0xff60);
    machine.nes.bus.ppu.scanline()
}

#[test]
fn mmc3_interrupts_after_the_chosen_number_of_lines() {
    // The pre-render line loads the counter; each line then takes one.
    for latch in [10, 50, 200] {
        let line = mmc3_irq_line(latch);
        let expected = u16::from(latch) - 1;
        assert!((expected..=expected + 1).contains(&line), "{latch}: {line}");
    }
}

#[test]
fn mmc3_counter_stands_still_without_rendering_and_when_disabled() {
    let mut machine = Rom::new(4, 2, 1).boot();
    machine.write(0x4017, 0x40);
    machine.write(0x2000, 0x08);
    machine.write(0xc000, 10);
    machine.write(0xc001, 0);
    machine.write(0xe001, 0);
    machine.allow_irq();
    machine.frames(2);
    assert_eq!(machine.peek(IRQ_COUNT), 0);
    machine.write(0x2001, 0x18);
    machine.frames(1);
    // The handler writes $E000, which also disables further interrupts.
    assert_eq!(machine.peek(IRQ_COUNT), 1);
    machine.frames(2);
    assert_eq!(machine.peek(IRQ_COUNT), 1);
}
