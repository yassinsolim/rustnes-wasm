//! iNES cartridges: header parsing, memory banks and battery RAM.

use crate::mappers::{self, Layout, Mapper, PrgRam};
use crate::state::{StateIo, fnv1a};
use std::fmt;

const HEADER_LEN: usize = 16;
const TRAINER_LEN: usize = 512;
const PRG_UNIT: usize = 0x4000;
const CHR_UNIT: usize = 0x2000;
const PRG_PAGE: usize = 0x2000;
const CHR_PAGE: usize = 0x0400;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mirroring {
    Horizontal,
    Vertical,
    SingleLow,
    SingleHigh,
    FourScreen,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RomError {
    NotInes,
    Truncated,
    NoProgram,
    UnsupportedMapper(u8),
}

impl fmt::Display for RomError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotInes => f.write_str("not an iNES file"),
            Self::Truncated => f.write_str("file is shorter than its header says"),
            Self::NoProgram => f.write_str("file contains no program ROM"),
            Self::UnsupportedMapper(id) => {
                write!(
                    f,
                    "mapper {id} is not supported (only 0, 1, 2, 3 and 4 are)"
                )
            }
        }
    }
}

impl std::error::Error for RomError {}

pub struct Cartridge {
    prg: Box<[u8]>,
    chr: Box<[u8]>,
    chr_is_ram: bool,
    prg_ram: [u8; 0x2000],
    battery: bool,
    mapper_id: u8,
    mapper: Box<dyn Mapper>,
    header_mirroring: Mirroring,
    fingerprint: u32,

    // Derived from the mapper registers.
    prg_pages: [usize; 4],
    chr_pages: [usize; 8],
    mirroring: Mirroring,
    ram_access: PrgRam,
}

impl Cartridge {
    pub fn parse(file: &[u8]) -> Result<Self, RomError> {
        let (header, mut rest) = file.split_at_checked(HEADER_LEN).ok_or(RomError::NotInes)?;
        if &header[..4] != b"NES\x1a" {
            return Err(RomError::NotInes);
        }
        // Old dumping tools left text in the last bytes, which makes the
        // upper half of the mapper number meaningless.
        let nes2 = header[7] & 0x0c == 0x08;
        let clean = nes2 || header[12..].iter().all(|&byte| byte == 0);
        let high = if clean { header[7] & 0xf0 } else { 0 };
        let mapper_id = high | header[6] >> 4;
        let mut take = |len: usize| {
            let (data, tail) = rest.split_at_checked(len).ok_or(RomError::Truncated)?;
            rest = tail;
            Ok(data)
        };

        let mut prg_ram = [0; 0x2000];
        if header[6] & 0x04 != 0 {
            prg_ram[0x1000..][..TRAINER_LEN].copy_from_slice(take(TRAINER_LEN)?);
        }
        if header[4] == 0 {
            return Err(RomError::NoProgram);
        }
        let prg: Box<[u8]> = take(usize::from(header[4]) * PRG_UNIT)?.into();
        let chr_rom = take(usize::from(header[5]) * CHR_UNIT)?;
        let chr_is_ram = chr_rom.is_empty();
        let chr: Box<[u8]> = if chr_is_ram {
            vec![0; CHR_UNIT].into()
        } else {
            chr_rom.into()
        };
        let header_mirroring = match (header[6] & 0x08 != 0, header[6] & 0x01 != 0) {
            (true, _) => Mirroring::FourScreen,
            (false, true) => Mirroring::Vertical,
            (false, false) => Mirroring::Horizontal,
        };
        let mapper =
            mappers::create(mapper_id, prg.len()).ok_or(RomError::UnsupportedMapper(mapper_id))?;
        let mut cart = Self {
            fingerprint: fnv1a(&file[HEADER_LEN..]) ^ u32::from(mapper_id),
            prg,
            chr,
            chr_is_ram,
            prg_ram,
            battery: header[6] & 0x02 != 0,
            mapper_id,
            mapper,
            header_mirroring,
            prg_pages: [0; 4],
            chr_pages: [0; 8],
            mirroring: header_mirroring,
            ram_access: PrgRam::ReadWrite,
        };
        cart.apply_layout();
        Ok(cart)
    }

    /// Resolves the mapper's bank numbers to offsets in the ROMs.
    fn apply_layout(&mut self) {
        let Layout {
            prg,
            chr,
            mirroring,
            prg_ram,
        } = self.mapper.layout();
        let prg_count = (self.prg.len() / PRG_PAGE) as i32;
        let chr_count = self.chr.len() / CHR_PAGE;
        self.prg_pages = prg.map(|bank| bank.rem_euclid(prg_count) as usize * PRG_PAGE);
        self.chr_pages = chr.map(|bank| usize::from(bank) % chr_count * CHR_PAGE);
        self.ram_access = prg_ram;
        self.mirroring = match (self.header_mirroring, mirroring) {
            (Mirroring::FourScreen, _) => Mirroring::FourScreen,
            (header, None) => header,
            (_, Some(mirroring)) => mirroring,
        };
    }

    pub fn mapper_id(&self) -> u8 {
        self.mapper_id
    }

    pub fn mapper_name(&self) -> &'static str {
        self.mapper.name()
    }

    pub fn mirroring(&self) -> Mirroring {
        self.mirroring
    }

    pub fn has_battery(&self) -> bool {
        self.battery
    }

    pub fn prg_size(&self) -> usize {
        self.prg.len()
    }

    /// Size of the character ROM, or 0 when the cartridge has RAM instead.
    pub fn chr_rom_size(&self) -> usize {
        if self.chr_is_ram { 0 } else { self.chr.len() }
    }

    /// Identifies the ROM for saves.
    pub fn fingerprint(&self) -> u32 {
        self.fingerprint
    }

    /// The 8 KiB program bank visible at an address from $8000.
    pub fn prg_bank_at(&self, addr: u16) -> usize {
        self.prg_pages[usize::from(addr >> 13 & 3)] / PRG_PAGE
    }

    /// Battery RAM, or `None` when the cartridge does not keep it.
    pub fn battery_ram(&self) -> Option<&[u8]> {
        self.battery.then_some(&self.prg_ram)
    }

    /// Restores battery RAM; returns whether it fitted.
    pub fn load_battery_ram(&mut self, data: &[u8]) -> bool {
        let fits = self.battery && data.len() == self.prg_ram.len();
        if fits {
            self.prg_ram.copy_from_slice(data);
        }
        fits
    }

    // --------------------------------------------------------------- buses

    /// Reads $6000 to $FFFF; `None` when nothing answers.
    pub(crate) fn cpu_read(&self, addr: u16) -> Option<u8> {
        if addr < 0x8000 {
            let index = usize::from(addr & 0x1fff);
            return (self.ram_access != PrgRam::Disabled).then(|| self.prg_ram[index]);
        }
        let page = self.prg_pages[usize::from(addr >> 13 & 3)];
        Some(self.prg[page | usize::from(addr) & (PRG_PAGE - 1)])
    }

    pub(crate) fn cpu_write(&mut self, addr: u16, value: u8, cycle: u64) {
        if addr < 0x8000 {
            if self.ram_access == PrgRam::ReadWrite {
                self.prg_ram[usize::from(addr & 0x1fff)] = value;
            }
        } else {
            self.mapper.write(addr, value, cycle);
            self.apply_layout();
        }
    }

    fn chr_offset(&self, addr: u16) -> usize {
        self.chr_pages[usize::from(addr >> 10 & 7)] | usize::from(addr) & (CHR_PAGE - 1)
    }

    pub(crate) fn chr_read(&self, addr: u16) -> u8 {
        self.chr[self.chr_offset(addr)]
    }

    pub(crate) fn chr_write(&mut self, addr: u16, value: u8) {
        if self.chr_is_ram {
            self.chr[self.chr_offset(addr)] = value;
        }
    }

    /// Where a nametable address lands in the 4 KiB of video RAM. Consoles
    /// have 2 KiB; the rest stands for the chip on four-screen cartridges.
    pub(crate) fn nametable_index(&self, addr: u16) -> usize {
        let addr = usize::from(addr & 0x0fff);
        match self.mirroring {
            Mirroring::Horizontal => addr >> 1 & 0x400 | addr & 0x3ff,
            Mirroring::Vertical => addr & 0x7ff,
            Mirroring::SingleLow => addr & 0x3ff,
            Mirroring::SingleHigh => 0x400 | addr & 0x3ff,
            Mirroring::FourScreen => addr,
        }
    }

    /// Tells the mapper what the PPU puts on its address bus.
    #[inline]
    pub(crate) fn watch_address(&mut self, addr: u16, clock: u64) {
        if self.mapper_id == 4 {
            self.mapper.watch_address(addr, clock);
        }
    }

    pub(crate) fn irq_line(&self) -> bool {
        self.mapper.irq_line()
    }

    pub(crate) fn state(&mut self, io: &mut dyn StateIo) {
        io.bytes(&mut self.prg_ram);
        if self.chr_is_ram {
            io.bytes(&mut self.chr);
        }
        self.mapper.state(io);
        self.apply_layout();
    }
}
