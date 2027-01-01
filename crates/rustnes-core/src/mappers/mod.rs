//! Bank-switching hardware. A mapper turns its registers into a [`Layout`];
//! the cartridge does the memory accesses.

mod cnrom;
mod mmc1;
mod mmc3;
mod nrom;
mod uxrom;

use crate::cartridge::Mirroring;
use crate::state::StateIo;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PrgRam {
    Disabled,
    ReadOnly,
    ReadWrite,
}

/// What the CPU and PPU see at the moment.
pub struct Layout {
    /// 8 KiB banks at $8000, $A000, $C000 and $E000. Negative numbers count
    /// from the end of the ROM.
    pub prg: [i32; 4],
    /// 1 KiB banks from $0000.
    pub chr: [u16; 8],
    /// `None` leaves it to the header.
    pub mirroring: Option<Mirroring>,
    pub prg_ram: PrgRam,
}

impl Default for Layout {
    fn default() -> Self {
        Self {
            prg: [0, 1, 2, 3],
            chr: [0, 1, 2, 3, 4, 5, 6, 7],
            mirroring: None,
            prg_ram: PrgRam::ReadWrite,
        }
    }
}

pub(crate) trait Mapper {
    fn name(&self) -> &'static str;
    fn layout(&self) -> Layout;
    /// A CPU write to $8000 or above.
    fn write(&mut self, _addr: u16, _value: u8, _cycle: u64) {}
    /// A new address on the PPU bus, with the time in dots.
    fn watch_address(&mut self, _addr: u16, _clock: u64) {}
    fn irq_line(&self) -> bool {
        false
    }
    fn state(&mut self, _io: &mut dyn StateIo) {}
}

pub(crate) fn create(id: u8, prg_len: usize) -> Option<Box<dyn Mapper>> {
    Some(match id {
        0 => Box::new(nrom::Nrom),
        1 => Box::new(mmc1::Mmc1::new(prg_len)),
        2 => Box::new(uxrom::Uxrom::default()),
        3 => Box::new(cnrom::Cnrom::default()),
        4 => Box::new(mmc3::Mmc3::default()),
        _ => return None,
    })
}

/// A 16 KiB bank as two 8 KiB ones.
fn pair(bank: u8) -> [i32; 2] {
    [i32::from(bank) * 2, i32::from(bank) * 2 + 1]
}
