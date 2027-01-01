//! Three original NES games with the assembler and tile builder that turn
//! their sources into iNES files.

pub mod asm;
pub mod gfx;

use asm::AsmError;

/// A cartridge whose source is part of this crate.
pub struct Homebrew {
    /// File name without the extension.
    pub id: &'static str,
    pub name: &'static str,
    /// Which way the two nametables repeat: side by side or stacked.
    vertical_mirroring: bool,
    program: &'static str,
    tiles: &'static str,
}

const COMMON: &str = include_str!("../asm/common.asm");

pub static HOMEBREW: [Homebrew; 3] = [
    Homebrew {
        id: "galactic-vanguard",
        name: "Galactic Vanguard",
        vertical_mirroring: true,
        program: include_str!("../asm/galactic-vanguard.asm"),
        tiles: include_str!("../gfx/galactic-vanguard.txt"),
    },
    Homebrew {
        id: "neon-dodger-arena",
        name: "Neon Dodger Arena",
        vertical_mirroring: true,
        program: include_str!("../asm/neon-dodger-arena.asm"),
        tiles: include_str!("../gfx/neon-dodger-arena.txt"),
    },
    Homebrew {
        id: "chiptune-studio",
        name: "2A03 Chiptune & Sprite Studio",
        vertical_mirroring: false,
        program: include_str!("../asm/chiptune-studio.asm"),
        tiles: include_str!("../gfx/chiptune-studio.txt"),
    },
];

impl Homebrew {
    /// Assembles the cartridge.
    pub fn build(&self) -> Result<Vec<u8>, AsmError> {
        let (chr, symbols) = gfx::build(self.tiles)?;
        let prg = asm::assemble(&[COMMON, self.program], &symbols)?;
        Ok(ines(&prg, &chr, self.vertical_mirroring))
    }
}

/// Wraps a program and its tiles as mapper 0.
fn ines(prg: &[u8], chr: &[u8], vertical_mirroring: bool) -> Vec<u8> {
    let mut file = b"NES\x1a".to_vec();
    file.extend([
        (prg.len() / 0x4000) as u8,
        (chr.len() / 0x2000) as u8,
        vertical_mirroring.into(),
    ]);
    file.resize(16, 0);
    file.extend_from_slice(prg);
    file.extend_from_slice(chr);
    file
}
