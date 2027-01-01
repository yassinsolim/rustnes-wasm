mod common;

use common::{Machine, NMI_COUNT, Rom};

const BLACK: u8 = 0x0f;
const SPRITE_ZERO: u8 = 0x40;
const OVERFLOW: u8 = 0x20;
const SHOW_ALL: u8 = 0x1e;

/// Tiles: 1 is solid colour 1, 2 has colour 2 in its left column and colour 3
/// in its top row, 3 is solid colour 3. Both pattern tables are the same.
/// Background palette n uses colours $n1 to $n3, sprite palette n $n5 to $n7.
fn canvas() -> Machine {
    let mut rom = Rom::new(0, 2, 1).flags(1);
    rom.chr.fill(0);
    for table in rom.chr.chunks_mut(0x1000) {
        table[0x10..0x18].fill(0xff);
        table[0x20] = 0xff;
        table[0x28..0x30].fill(0x80);
        table[0x28] = 0xff;
        table[0x30..0x40].fill(0xff);
    }
    let mut machine = rom.boot();
    for palette in 0..4u8 {
        let high = palette << 4;
        machine.vram_write(
            0x3f00 + u16::from(palette) * 4,
            &[BLACK, high | 1, high | 2, high | 3],
        );
        machine.vram_write(
            0x3f11 + u16::from(palette) * 4,
            &[high | 5, high | 6, high | 7],
        );
    }
    for index in 0..64 {
        machine.oam_write(index, [0xff; 4]);
    }
    machine
}

/// Turns rendering on and draws two frames.
fn show(machine: &mut Machine, [x, y]: [u8; 2], control: u8, mask: u8) {
    machine.run_until(|nes| nes.bus.ppu.scanline() == 245);
    machine.read(0x2002);
    machine.write(0x2000, control);
    machine.write(0x2005, x);
    machine.write(0x2005, y);
    machine.write(0x2003, 0);
    machine.write(0x2001, mask);
    machine.frames(2);
}

fn status_at(machine: &mut Machine, line: u16) -> u8 {
    machine.run_until(|nes| nes.bus.ppu.scanline() == line);
    machine.nes.bus.ppu.status()
}

// ------------------------------------------------------------- background

#[test]
fn background_tiles_use_their_attribute_palette() {
    let mut machine = canvas();
    machine.vram_write(0x2000 + 2 * 32 + 3, &[1]);
    machine.vram_write(0x2000 + 2 * 32 + 6, &[3]);
    // First attribute byte: palettes 0, 1 above 2, 3. Second: all 1.
    machine.vram_write(0x23c0, &[0b11_10_01_00, 0b01_01_01_01]);
    show(&mut machine, [0, 0], 0, SHOW_ALL);
    assert_eq!(machine.pixel(24, 16), 0x31);
    assert_eq!(machine.pixel(31, 23), 0x31);
    assert_eq!(machine.pixel(48, 16), 0x13);
    for (x, y) in [(23, 16), (32, 16), (24, 15), (24, 24)] {
        assert_eq!(machine.pixel(x, y), BLACK, "{x}, {y}");
    }
}

#[test]
fn both_bit_planes_form_the_colour() {
    let mut machine = canvas();
    machine.vram_write(0x2000 + 32 + 1, &[2]);
    show(&mut machine, [0, 0], 0, SHOW_ALL);
    assert_eq!(machine.pixel(8, 8), 3);
    assert_eq!(machine.pixel(15, 8), 3);
    assert_eq!(machine.pixel(8, 9), 2);
    assert_eq!(machine.pixel(9, 9), BLACK);
}

#[test]
fn scrolling_moves_by_single_dots_in_both_directions() {
    let mut machine = canvas();
    machine.vram_write(0x2000 + 10 * 32 + 10, &[2]);
    show(&mut machine, [13, 21], 0, SHOW_ALL);
    assert_eq!(machine.pixel(80 - 13, 80 - 21), 3);
    assert_eq!(machine.pixel(80 - 13, 81 - 21), 2);
    assert_eq!(machine.pixel(79 - 13, 80 - 21), BLACK);
    assert_eq!(machine.nes.bus.ppu.scroll(), (13, 21));
}

#[test]
fn scrolling_continues_in_the_next_nametable() {
    let mut machine = canvas(); // vertical mirroring: $2400 lies to the right
    machine.vram_write(0x2400 + 5 * 32, &[1]);
    show(&mut machine, [16, 0], 0, SHOW_ALL);
    assert_eq!(machine.pixel(240, 40), 1);
    assert_eq!(machine.pixel(239, 40), BLACK);
    show(&mut machine, [0, 0], 1, SHOW_ALL);
    assert_eq!(machine.pixel(0, 40), 1);
}

#[test]
fn the_left_columns_can_be_hidden() {
    let mut machine = canvas();
    machine.vram_write(0x2000, &[1, 1]);
    show(&mut machine, [0, 0], 0, 0x18);
    assert_eq!((machine.pixel(7, 0), machine.pixel(8, 0)), (BLACK, 1));
}

#[test]
fn greyscale_and_emphasis() {
    let mut machine = canvas();
    machine.vram_write(0x2000, &[1]);
    machine.vram_write(0x23c0, &[2]);
    show(&mut machine, [0, 0], 0, SHOW_ALL | 0xa1);
    assert_eq!(machine.pixel(0, 0), 0x20);
    assert_eq!(machine.nes.bus.ppu.emphasis()[0], 5);
}

#[test]
fn the_picture_is_the_backdrop_while_rendering_is_off() {
    let mut machine = canvas();
    machine.vram_write(0x2000, &[1]);
    show(&mut machine, [0, 0], 0, 0);
    assert!(machine.nes.bus.ppu.pixels().iter().all(|&c| c == BLACK));
    let mut rgba = vec![0; 256 * 240 * 4];
    machine.nes.render(&mut rgba);
    assert_eq!(rgba[..4], [0, 0, 0, 255]);
}

// ---------------------------------------------------------------- sprites

#[test]
fn sprites_appear_one_line_below_their_y() {
    let mut machine = canvas();
    machine.oam_write(5, [99, 2, 1, 120]);
    show(&mut machine, [0, 0], 0, SHOW_ALL);
    assert_eq!(machine.pixel(120, 99), BLACK);
    assert_eq!(machine.pixel(120, 100), 0x17);
    assert_eq!(machine.pixel(120, 107), 0x16);
    assert_eq!(machine.pixel(121, 107), BLACK);
    assert_eq!(machine.pixel(120, 108), BLACK);
}

#[test]
fn sprites_flip() {
    let mut machine = canvas();
    machine.oam_write(0, [99, 2, 0x40, 100]);
    machine.oam_write(1, [99, 2, 0x80, 120]);
    show(&mut machine, [0, 0], 0, SHOW_ALL);
    assert_eq!(
        (machine.pixel(107, 105), machine.pixel(100, 105)),
        (6, BLACK)
    );
    assert_eq!(
        (machine.pixel(127, 107), machine.pixel(127, 100)),
        (7, BLACK)
    );
}

#[test]
fn background_sprites_show_only_through_transparent_dots() {
    let mut machine = canvas();
    machine.vram_write(0x2000 + 10 * 32 + 10, &[1]);
    machine.oam_write(0, [79, 3, 0x20, 84]);
    machine.oam_write(1, [79, 3, 0x00, 76]);
    show(&mut machine, [0, 0], 0, SHOW_ALL);
    assert_eq!(machine.pixel(83, 80), 7, "in front");
    assert_eq!(machine.pixel(87, 80), 1, "behind");
    assert_eq!(machine.pixel(88, 80), 7, "behind, over nothing");
}

#[test]
fn the_first_sprite_wins_even_when_it_is_hidden_by_the_background() {
    let mut machine = canvas();
    machine.vram_write(0x2000 + 10 * 32 + 10, &[1]);
    machine.oam_write(0, [79, 3, 0x20, 80]);
    machine.oam_write(1, [79, 3, 0x01, 80]);
    machine.oam_write(2, [79, 3, 0x02, 120]);
    machine.oam_write(3, [79, 3, 0x03, 124]);
    show(&mut machine, [0, 0], 0, SHOW_ALL);
    assert_eq!(machine.pixel(80, 80), 1);
    assert_eq!(
        (machine.pixel(124, 80), machine.pixel(128, 80)),
        (0x27, 0x37)
    );
}

#[test]
fn a_line_shows_eight_sprites_and_reports_the_ninth() {
    let mut machine = canvas();
    for index in 0..8 {
        machine.oam_write(index, [99, 3, 0, 20 + index * 20]);
    }
    show(&mut machine, [0, 0], 0, SHOW_ALL);
    assert_eq!(status_at(&mut machine, 200) & OVERFLOW, 0);
    machine.run_until(|nes| nes.bus.ppu.scanline() == 245);
    machine.oam_write(8, [99, 3, 0, 180]);
    show(&mut machine, [0, 0], 0, SHOW_ALL);
    assert_eq!(machine.pixel(160, 100), 7);
    assert_eq!(machine.pixel(180, 100), BLACK);
    assert_eq!(status_at(&mut machine, 200) & OVERFLOW, OVERFLOW);
}

#[test]
fn tall_sprites_take_the_table_from_the_tile_number() {
    let mut rom = Rom::new(0, 2, 1);
    rom.chr.fill(0);
    rom.chr[0x1040..0x1048].fill(0xff); // tile $104: colour 1
    rom.chr[0x1058..0x1060].fill(0xff); // tile $105: colour 2
    let mut machine = rom.boot();
    machine.vram_write(0x3f00, &[BLACK]);
    machine.vram_write(0x3f11, &[0x15, 0x16]);
    machine.oam_write(0, [99, 0x05, 0x00, 100]);
    machine.oam_write(1, [99, 0x05, 0x80, 120]);
    for index in 2..64 {
        machine.oam_write(index, [0xff; 4]);
    }
    show(&mut machine, [0, 0], 0x20, SHOW_ALL);
    assert!(machine.nes.bus.ppu.tall_sprites());
    let column = |x| [100, 107, 108, 115, 116].map(|y| machine.pixel(x, y));
    assert_eq!(column(100), [0x15, 0x15, 0x16, 0x16, BLACK]);
    assert_eq!(column(120), [0x16, 0x16, 0x15, 0x15, BLACK]);
}

/// Sprite 0 over a solid background tile at 80, 80.
fn sprite_zero(x: u8, tile: u8, mask: u8) -> Machine {
    let mut machine = canvas();
    machine.vram_write(0x2000 + 10 * 32 + 10, &[1]);
    machine.vram_write(0x2000 + 10 * 32 + 31, &[1]);
    machine.vram_write(0x2000 + 10 * 32, &[1]);
    machine.oam_write(0, [81, tile, 0, x]);
    show(&mut machine, [0, 0], 0, mask);
    machine
}

#[test]
fn sprite_zero_hit_rises_where_opaque_dots_meet_and_falls_after_vblank() {
    let mut machine = sprite_zero(80, 1, SHOW_ALL);
    machine.run_until(|nes| nes.bus.ppu.scanline() == 0);
    machine.run_until(|nes| nes.bus.ppu.status() & SPRITE_ZERO != 0);
    let ppu = &machine.nes.bus.ppu;
    assert_eq!(ppu.scanline(), 82);
    assert!((81..100).contains(&ppu.dot()), "dot {}", ppu.dot());
    assert_eq!(status_at(&mut machine, 250) & SPRITE_ZERO, SPRITE_ZERO);
    assert_eq!(status_at(&mut machine, 0) & SPRITE_ZERO, 0);
}

#[test]
fn sprite_zero_does_not_hit_when_something_is_invisible() {
    let hit = |x, tile, mask| status_at(&mut sprite_zero(x, tile, mask), 230) & SPRITE_ZERO != 0;
    assert!(hit(80, 1, SHOW_ALL));
    assert!(!hit(100, 1, SHOW_ALL), "no background there");
    assert!(!hit(80, 0, SHOW_ALL), "transparent sprite");
    assert!(!hit(80, 1, 0x16), "background off");
    assert!(!hit(80, 1, 0x0e), "sprites off");
    assert!(!hit(255, 1, SHOW_ALL), "the last dot never counts");
    assert!(hit(254, 1, SHOW_ALL));
    assert!(hit(0, 1, SHOW_ALL));
    assert!(!hit(0, 1, 0x18), "hidden columns");
}

// -------------------------------------------------------------- registers

#[test]
fn reading_the_status_clears_vblank_and_the_write_toggle() {
    let mut machine = canvas();
    machine.run_until(|nes| nes.bus.ppu.scanline() == 242);
    machine.write(0x2006, 0x3f);
    assert_eq!(machine.read(0x2002) & 0x80, 0x80);
    assert_eq!(machine.read(0x2002) & 0x80, 0);
    machine.vram_write(0x2123, &[0x42]);
    assert_eq!(machine.vram_peek(0x2123), 0x42);
}

#[test]
fn vram_reads_lag_by_one_but_palette_reads_do_not() {
    let mut machine = canvas();
    machine.vram_write(0x2100, &[0x11, 0x22]);
    machine.vram_address(0x2100);
    machine.read(0x2007);
    assert_eq!(machine.read(0x2007), 0x11);
    assert_eq!(machine.read(0x2007), 0x22);
    machine.vram_address(0x3f01);
    assert_eq!(machine.read(0x2007) & 0x3f, 0x01);
}

#[test]
fn the_vram_address_can_step_down_a_column() {
    let mut machine = canvas();
    machine.write(0x2000, 0x04);
    machine.vram_write(0x2000, &[7, 8, 9]);
    assert_eq!(
        [0x2000, 0x2020, 0x2040].map(|addr| machine.vram_peek(addr)),
        [7, 8, 9]
    );
}

#[test]
fn sprite_backdrops_mirror_the_background_ones() {
    let mut machine = canvas();
    machine.vram_write(0x3f10, &[0x21]);
    machine.vram_write(0x3f04, &[0x22]);
    assert_eq!(machine.vram_peek(0x3f00), 0x21);
    assert_eq!(machine.vram_peek(0x3f14), 0x22);
    assert_eq!(machine.vram_peek(0x3f20), 0x21, "repeats every 32 bytes");
    let palette = machine.nes.bus.ppu.palette();
    assert_eq!((palette[0x10], palette[0x14]), (0x21, 0x22));
}

#[test]
fn oam_data_writes_advance_and_reads_do_not() {
    let mut machine = canvas();
    machine.write(0x2003, 0x08);
    machine.write(0x2004, 0x42);
    machine.write(0x2004, 0x43);
    machine.write(0x2003, 0x08);
    assert_eq!(machine.read(0x2004), 0x42);
    assert_eq!(machine.read(0x2004), 0x42);
    assert_eq!(machine.nes.bus.ppu.oam()[9], 0x43);
}

#[test]
fn registers_repeat_every_eight_bytes() {
    let mut machine = canvas();
    machine.write(0x3ff8, 0x24);
    assert_eq!(machine.nes.bus.ppu.control(), 0x24);
}

// ----------------------------------------------------------------- timing

/// CPU cycles of 600 frames.
fn cycles(mask: u8) -> f64 {
    let mut machine = canvas();
    show(&mut machine, [0, 0], 0, mask);
    (0..600).map(|_| f64::from(machine.nes.run_frame())).sum()
}

#[test]
fn frames_have_the_right_length() {
    // 341 × 262 dots, one less on every other frame while rendering.
    assert!((cycles(0) - 600.0 * 89_342.0 / 3.0).abs() < 8.0);
    assert!((cycles(SHOW_ALL) - 600.0 * 89_341.5 / 3.0).abs() < 8.0);
}

#[test]
fn enabling_nmi_during_vblank_triggers_it_again() {
    let mut machine = canvas();
    machine.run_until(|nes| nes.bus.ppu.scanline() == 243);
    let before = machine.peek(NMI_COUNT);
    for expected in 1..=2 {
        machine.write(0x2000, 0x80);
        machine.write(0x2000, 0x00);
        assert_eq!(machine.peek(NMI_COUNT), before + expected);
    }
    machine.read(0x2002);
    machine.write(0x2000, 0x80);
    machine.write(0x2000, 0x00);
    assert_eq!(machine.peek(NMI_COUNT), before + 2, "the flag was read");
}
