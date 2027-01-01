use super::{Layout, Mapper, pair};
use crate::state::StateIo;

/// Mapper 2: a switchable 16 KiB bank at $8000, the last one fixed at $C000.
#[derive(Default)]
pub struct Uxrom {
    bank: u8,
}

impl Mapper for Uxrom {
    fn name(&self) -> &'static str {
        "UxROM"
    }

    fn layout(&self) -> Layout {
        let [low, high] = pair(self.bank);
        Layout {
            prg: [low, high, -2, -1],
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
