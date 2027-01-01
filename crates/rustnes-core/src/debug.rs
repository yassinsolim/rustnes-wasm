//! Pictures and tables for the hardware debugger.

use crate::Nes;
use crate::palette::rgba;

pub const PATTERNS_WIDTH: usize = 256;
pub const PATTERNS_HEIGHT: usize = 128;
pub const NAMETABLES_WIDTH: usize = 512;
pub const NAMETABLES_HEIGHT: usize = 480;

/// The four colours of background palettes 0-3 or sprite palettes 4-7.
fn colors(palette_ram: &[u8; 32], palette: u8) -> [[u8; 4]; 4] {
    std::array::from_fn(|i| {
        let index = if i == 0 {
            0
        } else {
            usize::from(palette & 7) * 4 + i
        };
        rgba(palette_ram[index], 0)
    })
}

/// Draws one 8×8 tile with its top left pixel at `origin`.
fn draw_tile(
    nes: &Nes,
    pattern: u16,
    colors: &[[u8; 4]; 4],
    out: &mut [[u8; 4]],
    origin: usize,
    stride: usize,
) {
    for row in 0..8 {
        let low = nes.bus.cart.chr_read(pattern + row);
        let high = nes.bus.cart.chr_read(pattern + row + 8);
        let line = &mut out[origin + usize::from(row) * stride..][..8];
        for (x, pixel) in line.iter_mut().enumerate() {
            let color = low >> (7 - x) & 1 | (high >> (7 - x) & 1) << 1;
            *pixel = colors[usize::from(color)];
        }
    }
}

/// Draws both pattern tables side by side as 256×128 RGBA.
pub fn render_patterns(nes: &Nes, palette: u8, out: &mut [u8]) {
    let colors = colors(&nes.bus.ppu.palette(), palette);
    let out = out.as_chunks_mut::<4>().0;
    for tile in 0..512usize {
        let (column, row) = (tile % 16 + tile / 256 * 16, tile % 256 / 16);
        let origin = (row * PATTERNS_WIDTH + column) * 8;
        draw_tile(nes, tile as u16 * 16, &colors, out, origin, PATTERNS_WIDTH);
    }
}

/// Draws the four logical nametables as 512×480 RGBA.
pub fn render_nametables(nes: &Nes, out: &mut [u8]) {
    let ppu = &nes.bus.ppu;
    let palette_ram = ppu.palette();
    let palettes: [_; 4] = std::array::from_fn(|i| colors(&palette_ram, i as u8));
    let out = out.as_chunks_mut::<4>().0;
    for row in 0..60u16 {
        for column in 0..64u16 {
            let table = 0x2000 | (column / 32) << 10 | (row / 30) << 11;
            let (x, y) = (column % 32, row % 30);
            let tile = ppu.peek(table + y * 32 + x, &nes.bus.cart);
            let attribute = ppu.peek(table + 0x3c0 + y / 4 * 8 + x / 4, &nes.bus.cart);
            let palette = attribute >> ((y & 2) * 2 + (x & 2)) & 3;
            let pattern = ppu.background_table() | u16::from(tile) << 4;
            let origin = (usize::from(row) * NAMETABLES_WIDTH + usize::from(column)) * 8;
            let colors = &palettes[usize::from(palette)];
            draw_tile(nes, pattern, colors, out, origin, NAMETABLES_WIDTH);
        }
    }
}

/// An OAM entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Sprite {
    pub index: u8,
    /// Line above the sprite's first one, as stored.
    pub y: u8,
    pub tile: u8,
    pub attributes: u8,
    pub x: u8,
}

pub fn sprites(nes: &Nes) -> [Sprite; 64] {
    let (entries, _) = nes.bus.ppu.oam().as_chunks::<4>();
    std::array::from_fn(|index| {
        let [y, tile, attributes, x] = entries[index];
        Sprite {
            index: index as u8,
            y,
            tile,
            attributes,
            x,
        }
    })
}
