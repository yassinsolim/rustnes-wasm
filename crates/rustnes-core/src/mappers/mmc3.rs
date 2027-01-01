use super::{Layout, Mapper, PrgRam};
use crate::cartridge::Mirroring;
use crate::state::StateIo;

/// PPU dots that A12 must stay low before a rise counts. Filters out the
/// short dips between sprite fetches.
const LOW_TIME: u64 = 10;

/// Mapper 4: fine-grained banks and an interrupt counter clocked by the rise
/// of PPU address line 12, which happens once per scanline.
#[derive(Default)]
pub struct Mmc3 {
    select: u8,
    banks: [u8; 8],
    horizontal: bool,
    ram_protect: Option<u8>,
    irq_latch: u8,
    irq_counter: u8,
    irq_reload: bool,
    irq_enabled: bool,
    irq_pending: bool,
    a12_high: bool,
    a12_low_since: u64,
}

impl Mmc3 {
    fn clock_counter(&mut self) {
        if self.irq_counter == 0 || self.irq_reload {
            self.irq_counter = self.irq_latch;
            self.irq_reload = false;
        } else {
            self.irq_counter -= 1;
        }
        if self.irq_counter == 0 && self.irq_enabled {
            self.irq_pending = true;
        }
    }
}

impl Mapper for Mmc3 {
    fn name(&self) -> &'static str {
        "MMC3"
    }

    fn layout(&self) -> Layout {
        let [b0, b1, b2, b3, b4, b5, p0, p1] = self.banks;
        let (p0, p1) = (i32::from(p0 & 0x3f), i32::from(p1 & 0x3f));
        let prg = if self.select & 0x40 != 0 {
            [-2, p1, p0, -1]
        } else {
            [p0, p1, -2, -1]
        };
        let mut chr = [b0 & 0xfe, b0 | 1, b1 & 0xfe, b1 | 1, b2, b3, b4, b5].map(u16::from);
        if self.select & 0x80 != 0 {
            chr.rotate_left(4);
        }
        Layout {
            prg,
            chr,
            mirroring: Some(if self.horizontal {
                Mirroring::Horizontal
            } else {
                Mirroring::Vertical
            }),
            // Until the game sets it up, RAM works: many files expect that.
            prg_ram: match self.ram_protect {
                None => PrgRam::ReadWrite,
                Some(value) if value & 0x80 == 0 => PrgRam::Disabled,
                Some(value) if value & 0x40 != 0 => PrgRam::ReadOnly,
                Some(_) => PrgRam::ReadWrite,
            },
        }
    }

    fn write(&mut self, addr: u16, value: u8, _cycle: u64) {
        match addr & 0xe001 {
            0x8000 => self.select = value,
            0x8001 => self.banks[usize::from(self.select & 7)] = value,
            0xa000 => self.horizontal = value & 1 != 0,
            0xa001 => self.ram_protect = Some(value),
            0xc000 => self.irq_latch = value,
            0xc001 => {
                self.irq_counter = 0;
                self.irq_reload = true;
            }
            0xe000 => {
                self.irq_enabled = false;
                self.irq_pending = false;
            }
            _ => self.irq_enabled = true,
        }
    }

    fn watch_address(&mut self, addr: u16, clock: u64) {
        let high = addr & 0x1000 != 0;
        if high && !self.a12_high && clock - self.a12_low_since >= LOW_TIME {
            self.clock_counter();
        }
        if !high && self.a12_high {
            self.a12_low_since = clock;
        }
        self.a12_high = high;
    }

    fn irq_line(&self) -> bool {
        self.irq_pending
    }

    fn state(&mut self, io: &mut dyn StateIo) {
        io.u8(&mut self.select);
        io.bytes(&mut self.banks);
        io.bool(&mut self.horizontal);
        let mut protect_set = self.ram_protect.is_some();
        let mut protect = self.ram_protect.unwrap_or(0);
        io.bool(&mut protect_set);
        io.u8(&mut protect);
        self.ram_protect = protect_set.then_some(protect);
        io.u8(&mut self.irq_latch);
        io.u8(&mut self.irq_counter);
        io.bool(&mut self.irq_reload);
        io.bool(&mut self.irq_enabled);
        io.bool(&mut self.irq_pending);
        io.bool(&mut self.a12_high);
        io.u64(&mut self.a12_low_since);
    }
}
