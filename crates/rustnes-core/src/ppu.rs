//! 2C02 picture processing unit, emulated one dot at a time.

use crate::cartridge::Cartridge;
use crate::state::StateIo;

pub const WIDTH: usize = 256;
pub const HEIGHT: usize = 240;

const VBLANK_LINE: u16 = 241;
const PRERENDER_LINE: u16 = 261;
const LAST_DOT: u16 = 340;
/// Frames after which an undriven bit of the data bus reads as zero.
const LATCH_FRAMES: u8 = 36;
const NEVER: u16 = u16::MAX;

mod ctrl {
    pub const INCREMENT_32: u8 = 0x04;
    pub const SPRITE_TABLE: u8 = 0x08;
    pub const BACKGROUND_TABLE: u8 = 0x10;
    pub const TALL_SPRITES: u8 = 0x20;
    pub const NMI: u8 = 0x80;
}

mod mask {
    pub const GREYSCALE: u8 = 0x01;
    pub const BACKGROUND_LEFT: u8 = 0x02;
    pub const SPRITES_LEFT: u8 = 0x04;
    pub const BACKGROUND: u8 = 0x08;
    pub const SPRITES: u8 = 0x10;
    pub const RENDERING: u8 = BACKGROUND | SPRITES;
}

pub mod status {
    pub const OVERFLOW: u8 = 0x20;
    pub const SPRITE_ZERO: u8 = 0x40;
    pub const VBLANK: u8 = 0x80;
}

/// Bits of `sprite_line` above the 4-bit colour.
mod dot {
    pub const BEHIND: u8 = 0x20;
    pub const SPRITE_ZERO: u8 = 0x40;
}

pub struct Ppu {
    ctrl: u8,
    mask: u8,
    status: u8,
    oam_addr: u8,
    /// Current VRAM address ("loopy v"): yyy NN YYYYY XXXXX while rendering.
    v: u16,
    /// Address of the top left of the picture ("loopy t").
    t: u16,
    fine_x: u8,
    /// Whether the next $2005/$2006 write is the second one.
    w: bool,
    read_buffer: u8,
    /// Last value on the PPU's data bus.
    latch: u8,
    /// Frames since each bit of the latch was driven.
    latch_age: [u8; 8],

    scanline: u16,
    dot: u16,
    odd_frame: bool,
    frame: u64,
    clock: u64,
    /// Rendering as of the previous dot; the switch takes effect one later.
    rendering: bool,
    suppress_vblank: bool,

    tile: u8,
    attribute: u8,
    pattern_low: u8,
    shift_low: u16,
    shift_high: u16,
    attribute_low: u16,
    attribute_high: u16,

    /// Sprites found for the next line, four bytes each.
    line_sprites: [u8; 32],
    line_sprite_count: u8,
    line_has_sprite_zero: bool,
    /// Dot of this line on which the overflow flag goes up, or `NEVER`.
    overflow_dot: u16,
    sprite_pattern_low: u8,
    /// Sprite dots of the next line: colour, priority and sprite-0 marker.
    sprite_line: [u8; WIDTH],

    oam: [u8; 256],
    palette: [u8; 32],
    vram: [u8; 0x1000],
    pixels: Box<[u8]>,
    /// Colour emphasis bits of each line.
    emphasis: [u8; HEIGHT],
}

impl Ppu {
    pub(crate) fn new() -> Self {
        Self {
            ctrl: 0,
            mask: 0,
            status: 0,
            oam_addr: 0,
            v: 0,
            t: 0,
            fine_x: 0,
            w: false,
            read_buffer: 0,
            latch: 0,
            latch_age: [0; 8],
            scanline: 0,
            dot: 0,
            odd_frame: false,
            frame: 0,
            clock: 0,
            rendering: false,
            suppress_vblank: false,
            tile: 0,
            attribute: 0,
            pattern_low: 0,
            shift_low: 0,
            shift_high: 0,
            attribute_low: 0,
            attribute_high: 0,
            line_sprites: [0xff; 32],
            line_sprite_count: 0,
            line_has_sprite_zero: false,
            overflow_dot: NEVER,
            sprite_pattern_low: 0,
            sprite_line: [0; WIDTH],
            oam: [0; 256],
            palette: [0x0f; 32],
            vram: [0; 0x1000],
            pixels: vec![0x0f; WIDTH * HEIGHT].into(),
            emphasis: [0; HEIGHT],
        }
    }

    pub(crate) fn reset(&mut self) {
        self.ctrl = 0;
        self.mask = 0;
        self.rendering = false;
        self.t = 0;
        self.fine_x = 0;
        self.w = false;
        self.read_buffer = 0;
        self.odd_frame = false;
    }

    // ---------------------------------------------------------- inspection

    /// Colour numbers (0 to 63) of the last picture, row by row.
    pub fn pixels(&self) -> &[u8] {
        &self.pixels
    }

    /// Emphasis bits (red, green, blue) of each line.
    pub fn emphasis(&self) -> &[u8; HEIGHT] {
        &self.emphasis
    }

    pub fn oam(&self) -> &[u8; 256] {
        &self.oam
    }

    /// Palette RAM with the mirrored entries resolved.
    pub fn palette(&self) -> [u8; 32] {
        std::array::from_fn(|i| self.palette[palette_index(i as u16)])
    }

    /// 0 to 239 draw, 241 starts VBlank, 261 is the pre-render line.
    pub fn scanline(&self) -> u16 {
        self.scanline
    }

    pub fn dot(&self) -> u16 {
        self.dot
    }

    /// Pictures completed since power-on.
    pub fn frame(&self) -> u64 {
        self.frame
    }

    pub fn control(&self) -> u8 {
        self.ctrl
    }

    pub fn mask(&self) -> u8 {
        self.mask
    }

    pub fn status(&self) -> u8 {
        self.status
    }

    pub fn tall_sprites(&self) -> bool {
        self.ctrl & ctrl::TALL_SPRITES != 0
    }

    pub fn background_table(&self) -> u16 {
        u16::from(self.ctrl & ctrl::BACKGROUND_TABLE) << 8
    }

    pub fn sprite_table(&self) -> u16 {
        u16::from(self.ctrl & ctrl::SPRITE_TABLE) << 9
    }

    /// Scroll position in the 512×480 nametable plane.
    pub fn scroll(&self) -> (u16, u16) {
        let x = (self.t & 0x1f) << 3 | u16::from(self.fine_x) | (self.t & 0x400) >> 2;
        let y = (self.t >> 5 & 0x1f) << 3 | self.t >> 12 & 7;
        (x, y + if self.t & 0x800 != 0 { 240 } else { 0 })
    }

    /// Reads pattern, nametable or palette memory without side effects.
    pub fn peek(&self, addr: u16, cart: &Cartridge) -> u8 {
        match addr & 0x3fff {
            0x3f00.. => self.palette[palette_index(addr)],
            addr @ 0x2000.. => self.vram[cart.nametable_index(addr)],
            addr => cart.chr_read(addr),
        }
    }

    // ----------------------------------------------------------- registers

    pub(crate) fn nmi_line(&self) -> bool {
        self.ctrl & ctrl::NMI != 0 && self.status & status::VBLANK != 0
    }

    /// Notes which bits of the latch a register access drives.
    fn refresh_latch(&mut self, bits: u8) {
        for (bit, age) in self.latch_age.iter_mut().enumerate() {
            if bits >> bit & 1 != 0 {
                *age = 0;
            }
        }
    }

    fn decay_latch(&mut self) {
        for (bit, age) in self.latch_age.iter_mut().enumerate() {
            *age = age.saturating_add(1);
            if *age > LATCH_FRAMES {
                self.latch &= !(1 << bit);
            }
        }
    }

    pub(crate) fn read_register(&mut self, addr: u16, cart: &mut Cartridge) -> u8 {
        match addr & 7 {
            2 => {
                self.refresh_latch(0xe0);
                self.latch = self.status & 0xe0 | self.latch & 0x1f;
                self.status &= !status::VBLANK;
                self.w = false;
                if self.scanline == VBLANK_LINE && self.dot == 0 {
                    // The read wins the race: no flag and no NMI this frame.
                    self.suppress_vblank = true;
                }
            }
            4 => {
                self.refresh_latch(0xff);
                self.latch = if self.drawing() && (1..=64).contains(&self.dot) {
                    0xff // secondary OAM is being cleared
                } else {
                    self.oam[usize::from(self.oam_addr)]
                };
            }
            7 => {
                let addr = self.v & 0x3fff;
                if addr >= 0x3f00 {
                    self.refresh_latch(0x3f);
                    let color = self.palette[palette_index(addr)] & self.color_mask();
                    self.latch = color | self.latch & 0xc0;
                    self.read_buffer = self.vram[cart.nametable_index(addr)];
                } else {
                    self.refresh_latch(0xff);
                    self.latch = self.read_buffer;
                    self.read_buffer = self.peek(addr, cart);
                }
                self.advance_address(cart);
            }
            _ => {}
        }
        self.latch
    }

    pub(crate) fn write_register(&mut self, addr: u16, value: u8, cart: &mut Cartridge) {
        self.latch = value;
        self.latch_age = [0; 8];
        match addr & 7 {
            0 => {
                self.ctrl = value;
                self.t = self.t & !0x0c00 | u16::from(value & 3) << 10;
            }
            1 => self.mask = value,
            3 => self.oam_addr = value,
            4 if self.drawing() => {
                // The write is lost and disturbs the address instead.
                self.oam_addr = self.oam_addr.wrapping_add(4);
            }
            4 => {
                // Attribute bits 2 to 4 do not exist.
                let stored = if self.oam_addr & 3 == 2 {
                    value & 0xe3
                } else {
                    value
                };
                self.oam[usize::from(self.oam_addr)] = stored;
                self.oam_addr = self.oam_addr.wrapping_add(1);
            }
            5 => {
                let value16 = u16::from(value);
                if self.w {
                    self.t = self.t & !0x73e0 | (value16 & 0x07) << 12 | (value16 & 0xf8) << 2;
                } else {
                    self.t = self.t & !0x001f | value16 >> 3;
                    self.fine_x = value & 7;
                }
                self.w = !self.w;
            }
            6 => {
                if self.w {
                    self.t = self.t & 0xff00 | u16::from(value);
                    self.v = self.t;
                    cart.watch_address(self.v, self.clock);
                } else {
                    self.t = self.t & 0x00ff | u16::from(value & 0x3f) << 8;
                }
                self.w = !self.w;
            }
            7 => {
                match self.v & 0x3fff {
                    addr @ 0x3f00.. => self.palette[palette_index(addr)] = value & 0x3f,
                    addr @ 0x2000.. => self.vram[cart.nametable_index(addr)] = value,
                    addr => cart.chr_write(addr, value),
                }
                self.advance_address(cart);
            }
            _ => {}
        }
    }

    /// Whether the PPU is fetching, which makes register access misbehave.
    fn drawing(&self) -> bool {
        self.rendering && (self.scanline < HEIGHT as u16 || self.scanline == PRERENDER_LINE)
    }

    fn color_mask(&self) -> u8 {
        if self.mask & mask::GREYSCALE != 0 {
            0x30
        } else {
            0x3f
        }
    }

    fn advance_address(&mut self, cart: &mut Cartridge) {
        if self.drawing() {
            self.increment_x();
            self.increment_y();
        } else {
            let step = if self.ctrl & ctrl::INCREMENT_32 != 0 {
                32
            } else {
                1
            };
            self.v = self.v.wrapping_add(step) & 0x7fff;
        }
        cart.watch_address(self.v, self.clock);
    }

    // -------------------------------------------------------------- timing

    pub(crate) fn tick(&mut self, cart: &mut Cartridge) {
        self.clock += 1;
        self.dot += 1;
        if self.dot > LAST_DOT {
            self.dot = 0;
            self.scanline += 1;
            if self.scanline > PRERENDER_LINE {
                self.scanline = 0;
                self.odd_frame = !self.odd_frame;
            }
        }
        match self.scanline {
            0..=239 => self.render_dot(cart),
            VBLANK_LINE if self.dot == 1 => {
                if !std::mem::take(&mut self.suppress_vblank) {
                    self.status |= status::VBLANK;
                }
                self.frame += 1;
                self.decay_latch();
            }
            PRERENDER_LINE => {
                if self.dot == 1 {
                    self.status = 0;
                }
                self.render_dot(cart);
                // Odd frames are one dot shorter while rendering.
                if self.dot == LAST_DOT - 1 && self.odd_frame && self.rendering {
                    self.dot = LAST_DOT;
                }
            }
            _ => {}
        }
        self.rendering = self.mask & mask::RENDERING != 0;
    }

    fn render_dot(&mut self, cart: &mut Cartridge) {
        let visible = self.scanline < HEIGHT as u16;
        if visible && (1..=WIDTH as u16).contains(&self.dot) {
            self.output_pixel();
        }
        if self.dot == 65 {
            self.line_sprite_count = 0;
            self.line_has_sprite_zero = false;
            self.overflow_dot = NEVER;
            if self.rendering && visible {
                self.find_sprites();
            }
        }
        if self.dot == self.overflow_dot {
            self.status |= status::OVERFLOW;
        }
        if self.dot == 257 {
            self.sprite_line.fill(0);
        }
        if !self.rendering {
            return;
        }
        match self.dot {
            1..=256 | 321..=336 => self.fetch_background(cart),
            257..=320 => {
                if self.dot == 257 {
                    self.v = self.v & !0x041f | self.t & 0x041f;
                }
                if !visible && (280..=304).contains(&self.dot) {
                    self.v = self.v & !0x7be0 | self.t & 0x7be0;
                }
                self.oam_addr = 0;
                self.fetch_sprite(cart);
            }
            337 | 339 => cart.watch_address(0x2000 | self.v & 0x0fff, self.clock),
            _ => {}
        }
    }

    // ---------------------------------------------------------- background

    fn fetch_background(&mut self, cart: &mut Cartridge) {
        self.shift_low <<= 1;
        self.shift_high <<= 1;
        self.attribute_low <<= 1;
        self.attribute_high <<= 1;
        let v = self.v;
        let pattern = self.background_table() | u16::from(self.tile) << 4 | v >> 12 & 7;
        // Each fetch drives its address on one dot and reads on the next.
        match (self.dot - 1) & 7 {
            0 => cart.watch_address(0x2000 | v & 0x0fff, self.clock),
            1 => self.tile = self.vram[cart.nametable_index(0x2000 | v & 0x0fff)],
            3 => {
                let addr = 0x23c0 | v & 0x0c00 | v >> 4 & 0x38 | v >> 2 & 0x07;
                let quadrant = v >> 4 & 4 | v & 2;
                self.attribute = self.vram[cart.nametable_index(addr)] >> quadrant & 3;
            }
            4 => cart.watch_address(pattern, self.clock),
            5 => self.pattern_low = cart.chr_read(pattern),
            7 => {
                self.shift_low |= u16::from(self.pattern_low);
                self.shift_high |= u16::from(cart.chr_read(pattern | 8));
                self.attribute_low |= if self.attribute & 1 != 0 { 0xff } else { 0 };
                self.attribute_high |= if self.attribute & 2 != 0 { 0xff } else { 0 };
                self.increment_x();
                if self.dot == 256 {
                    self.increment_y();
                }
            }
            _ => {}
        }
    }

    fn increment_x(&mut self) {
        if self.v & 0x1f == 31 {
            self.v = self.v & !0x1f ^ 0x0400;
        } else {
            self.v += 1;
        }
    }

    fn increment_y(&mut self) {
        if self.v & 0x7000 != 0x7000 {
            self.v += 0x1000;
            return;
        }
        self.v &= 0x0fff;
        match self.v >> 5 & 0x1f {
            29 => self.v = self.v & !0x03e0 ^ 0x0800,
            // Rows 30 and 31 hold attributes; starting there does not flip.
            31 => self.v &= !0x03e0,
            _ => self.v += 0x20,
        }
    }

    // ------------------------------------------------------------- sprites

    fn sprite_height(&self) -> u16 {
        if self.tall_sprites() { 16 } else { 8 }
    }

    /// Picks the first eight sprites on the next line. The chip spends dots 65
    /// to 256 on this, which only the overflow flag makes visible.
    fn find_sprites(&mut self) {
        let height = self.sprite_height();
        let on_line = |y: u8| {
            self.scanline
                .checked_sub(y.into())
                .is_some_and(|row| row < height)
        };
        let mut found = 0;
        let mut index = 0;
        let mut dot = 65;
        while index < 64 && found < 8 {
            let sprite = &self.oam[index * 4..index * 4 + 4];
            if on_line(sprite[0]) {
                self.line_sprites[found * 4..found * 4 + 4].copy_from_slice(sprite);
                self.line_has_sprite_zero |= index == 0;
                found += 1;
                dot += 6; // to copy the other three bytes
            }
            index += 1;
            dot += 2;
        }
        self.line_sprite_count = found as u8;
        // Looking for a ninth sprite, the chip also steps through the other
        // bytes of each entry, so overflow is reported wrongly at times.
        let mut byte = 0;
        while index < 64 {
            if on_line(self.oam[index * 4 + byte]) {
                self.overflow_dot = dot + 1;
                break;
            }
            index += 1;
            dot += 2;
            byte = (byte + 1) & 3;
        }
    }

    fn fetch_sprite(&mut self, cart: &mut Cartridge) {
        let step = self.dot - 257;
        let slot = usize::from(step >> 3);
        let phase = step & 7;
        match phase {
            0 | 2 => cart.watch_address(0x2000 | self.v & 0x0fff, self.clock),
            4 | 5 | 7 => {
                let addr = self.sprite_pattern(slot);
                match phase {
                    4 => cart.watch_address(addr, self.clock),
                    5 => self.sprite_pattern_low = cart.chr_read(addr),
                    _ => {
                        let high = cart.chr_read(addr | 8);
                        self.draw_sprite(slot, high);
                    }
                }
            }
            _ => {}
        }
    }

    /// Address of a sprite's pattern row. Unused slots fetch tile $FF.
    fn sprite_pattern(&self, slot: usize) -> u16 {
        let (y, tile, attributes) = if slot < usize::from(self.line_sprite_count) {
            let sprite = &self.line_sprites[slot * 4..];
            (sprite[0], sprite[1], sprite[2])
        } else {
            (0xff, 0xff, 0)
        };
        let height = self.sprite_height();
        let mut row = self.scanline.wrapping_sub(y.into()) & (height - 1);
        if attributes & 0x80 != 0 {
            row = height - 1 - row;
        }
        if height == 16 {
            let table = u16::from(tile & 1) << 12;
            table | u16::from(tile & 0xfe) << 4 | (row & 8) << 1 | row & 7
        } else {
            self.sprite_table() | u16::from(tile) << 4 | row
        }
    }

    fn draw_sprite(&mut self, slot: usize, pattern_high: u8) {
        if slot >= usize::from(self.line_sprite_count) {
            return;
        }
        let (attributes, x) = (
            self.line_sprites[slot * 4 + 2],
            self.line_sprites[slot * 4 + 3],
        );
        let mut base = (attributes & 3) << 2;
        if attributes & 0x20 != 0 {
            base |= dot::BEHIND;
        }
        if slot == 0 && self.line_has_sprite_zero {
            base |= dot::SPRITE_ZERO;
        }
        for (i, target) in self.sprite_line[x.into()..].iter_mut().take(8).enumerate() {
            let bit = if attributes & 0x40 != 0 { i } else { 7 - i };
            let color = self.sprite_pattern_low >> bit & 1 | (pattern_high >> bit & 1) << 1;
            // The sprite that comes first in OAM wins, even when it is behind.
            if color != 0 && *target == 0 {
                *target = base | color;
            }
        }
    }

    // -------------------------------------------------------------- output

    fn output_pixel(&mut self) {
        let x = usize::from(self.dot - 1);
        let index = if self.rendering {
            self.mix_layers(x)
        } else if self.v & 0x3f00 == 0x3f00 {
            palette_index(self.v)
        } else {
            0
        };
        let y = usize::from(self.scanline);
        self.pixels[y * WIDTH + x] = self.palette[index] & self.color_mask();
        if x == 0 {
            self.emphasis[y] = self.mask >> 5;
        }
    }

    fn mix_layers(&mut self, x: usize) -> usize {
        let shown =
            |layer: u8, left: u8| self.mask & layer != 0 && (x >= 8 || self.mask & left != 0);
        let background = if shown(mask::BACKGROUND, mask::BACKGROUND_LEFT) {
            let bit = 15 - self.fine_x;
            (self.shift_low >> bit & 1
                | (self.shift_high >> bit & 1) << 1
                | (self.attribute_low >> bit & 1) << 2
                | (self.attribute_high >> bit & 1) << 3) as u8
        } else {
            0
        };
        let sprite = if shown(mask::SPRITES, mask::SPRITES_LEFT) {
            self.sprite_line[x]
        } else {
            0
        };
        let sprite_color = usize::from(sprite & 0x0f) | 0x10;
        match (background & 3, sprite) {
            (0, 0) => 0,
            (0, _) => sprite_color,
            (_, 0) => background.into(),
            _ => {
                if sprite & dot::SPRITE_ZERO != 0 && x != 255 {
                    self.status |= status::SPRITE_ZERO;
                }
                if sprite & dot::BEHIND != 0 {
                    background.into()
                } else {
                    sprite_color
                }
            }
        }
    }

    pub(crate) fn state(&mut self, io: &mut dyn StateIo) {
        for byte in [
            &mut self.ctrl,
            &mut self.mask,
            &mut self.status,
            &mut self.oam_addr,
            &mut self.fine_x,
            &mut self.read_buffer,
            &mut self.latch,
            &mut self.tile,
            &mut self.attribute,
            &mut self.pattern_low,
            &mut self.line_sprite_count,
            &mut self.sprite_pattern_low,
        ] {
            io.u8(byte);
        }
        for word in [
            &mut self.v,
            &mut self.t,
            &mut self.scanline,
            &mut self.dot,
            &mut self.overflow_dot,
            &mut self.shift_low,
            &mut self.shift_high,
            &mut self.attribute_low,
            &mut self.attribute_high,
        ] {
            io.u16(word);
        }
        for flag in [
            &mut self.w,
            &mut self.odd_frame,
            &mut self.rendering,
            &mut self.suppress_vblank,
            &mut self.line_has_sprite_zero,
        ] {
            io.bool(flag);
        }
        io.u64(&mut self.frame);
        io.u64(&mut self.clock);
        io.bytes(&mut self.line_sprites);
        io.bytes(&mut self.sprite_line);
        io.bytes(&mut self.latch_age);
        io.bytes(&mut self.oam);
        io.bytes(&mut self.palette);
        io.bytes(&mut self.vram);
        io.bytes(&mut self.pixels);
        io.bytes(&mut self.emphasis);
        // A crafted state must not lead to an index out of bounds.
        self.fine_x &= 7;
        self.scanline = self.scanline.min(PRERENDER_LINE);
        self.dot = self.dot.min(LAST_DOT);
        self.line_sprite_count = self.line_sprite_count.min(8);
    }
}

/// Index into palette RAM: the backdrop entries of the sprite palettes are
/// the same cells as those of the background.
fn palette_index(addr: u16) -> usize {
    let index = usize::from(addr & 0x1f);
    if index & 0x13 == 0x10 {
        index & 0x0f
    } else {
        index
    }
}
