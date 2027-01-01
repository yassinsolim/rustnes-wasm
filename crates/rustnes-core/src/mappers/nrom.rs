use super::{Layout, Mapper};

/// Mapper 0: no switching. A 16 KiB program appears twice.
pub struct Nrom;

impl Mapper for Nrom {
    fn name(&self) -> &'static str {
        "NROM"
    }

    fn layout(&self) -> Layout {
        Layout::default()
    }
}
