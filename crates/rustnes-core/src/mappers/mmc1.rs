use super::{Layout, Mapper, PrgRam, pair};
use crate::cartridge::Mirroring;
use crate::state::StateIo;

/// Mapper 1: registers loaded one bit at a time through a shift register.
pub struct Mmc1 {
    shift: u8,
    shifted: u8,
    control: u8,
    chr: [u8; 2],
    prg: u8,
    last_write: u64,
    /// 512 KiB boards use a graphics bank line to pick the program half.
    large_prg: bool,
}

impl Mmc1 {
    pub fn new(prg_len: usize) -> Self {
        Self {
            shift: 0,
            shifted: 0,
            control: 0x0c,
            chr: [0; 2],
            prg: 0,
            last_write: 0,
            large_prg: prg_len > 0x4_0000,
        }
    }
}

impl Mapper for Mmc1 {
    fn name(&self) -> &'static str {
        "MMC1"
    }

    fn layout(&self) -> Layout {
        let outer = if self.large_prg {
            self.chr[0] & 0x10
        } else {
            0
        };
        let bank = self.prg & 0x0f;
        let (low, high) = match self.control >> 2 & 3 {
            0 | 1 => (bank & 0x0e, bank | 0x01),
            2 => (0, bank),
            _ => (bank, 0x0f),
        };
        // Smaller ROMs ignore the upper bank lines, so $0F is the last bank.
        let [a, b] = pair(outer | low);
        let [c, d] = pair(outer | high);
        let (left, right) = if self.control & 0x10 != 0 {
            (self.chr[0], self.chr[1])
        } else {
            (self.chr[0] & 0x1e, self.chr[0] | 0x01)
        };
        Layout {
            prg: [a, b, c, d],
            chr: std::array::from_fn(|i| {
                let bank = if i < 4 { left } else { right };
                u16::from(bank) * 4 + (i as u16 & 3)
            }),
            mirroring: Some(match self.control & 3 {
                0 => Mirroring::SingleLow,
                1 => Mirroring::SingleHigh,
                2 => Mirroring::Vertical,
                _ => Mirroring::Horizontal,
            }),
            prg_ram: if self.prg & 0x10 != 0 {
                PrgRam::Disabled
            } else {
                PrgRam::ReadWrite
            },
        }
    }

    fn write(&mut self, addr: u16, value: u8, cycle: u64) {
        // The second write of a read-modify-write instruction is ignored.
        let consecutive = cycle == self.last_write + 1;
        self.last_write = cycle;
        if consecutive {
            return;
        }
        if value & 0x80 != 0 {
            self.shift = 0;
            self.shifted = 0;
            self.control |= 0x0c;
            return;
        }
        self.shift |= (value & 1) << self.shifted;
        self.shifted += 1;
        if self.shifted == 5 {
            match addr >> 13 & 3 {
                0 => self.control = self.shift,
                1 => self.chr[0] = self.shift,
                2 => self.chr[1] = self.shift,
                _ => self.prg = self.shift,
            }
            self.shift = 0;
            self.shifted = 0;
        }
    }

    fn state(&mut self, io: &mut dyn StateIo) {
        io.u8(&mut self.shift);
        io.u8(&mut self.shifted);
        io.u8(&mut self.control);
        io.bytes(&mut self.chr);
        io.u8(&mut self.prg);
        io.u64(&mut self.last_write);
        self.shifted = self.shifted.min(4);
    }
}
