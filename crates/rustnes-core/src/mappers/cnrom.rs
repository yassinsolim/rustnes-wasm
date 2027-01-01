use super::{Layout, Mapper};
use crate::state::StateIo;

/// Mapper 3: fixed program, switchable 8 KiB of graphics.
#[derive(Default)]
pub struct Cnrom {
    bank: u8,
}

impl Mapper for Cnrom {
    fn name(&self) -> &'static str {
        "CNROM"
    }

    fn layout(&self) -> Layout {
        Layout {
            chr: std::array::from_fn(|i| u16::from(self.bank) * 8 + i as u16),
            ..Layout::default()
        }
    }

    fn write(&mut self, _addr: u16, value: u8, _cycle: u64) {
        self.bank = value;
    }

    fn state(&mut self, io: &mut dyn StateIo) {
        io.u8(&mut self.bank);
    }
}
