//! NES emulator core without dependencies.

pub mod apu;
mod bus;
pub mod cartridge;
pub mod cpu;
pub mod debug;
pub mod disasm;
mod mappers;
pub mod opcodes;
pub mod palette;
pub mod ppu;
pub mod state;

pub use bus::Bus;
pub use cartridge::{Cartridge, Mirroring, RomError};
pub use cpu::Cpu;
pub use state::{Rewind, StateError};

use state::{Reader, StateIo, Writer};

/// Controller bits, in the order the hardware shifts them out.
pub mod button {
    pub const A: u8 = 0x01;
    pub const B: u8 = 0x02;
    pub const SELECT: u8 = 0x04;
    pub const START: u8 = 0x08;
    pub const UP: u8 = 0x10;
    pub const DOWN: u8 = 0x20;
    pub const LEFT: u8 = 0x40;
    pub const RIGHT: u8 = 0x80;
}

pub struct Nes {
    pub cpu: Cpu,
    pub bus: Bus,
}

impl Nes {
    /// Inserts an iNES file and switches the console on.
    pub fn new(file: &[u8]) -> Result<Self, RomError> {
        let mut nes = Self {
            cpu: Cpu::default(),
            bus: Bus::new(Cartridge::parse(file)?),
        };
        nes.cpu.reset(&mut nes.bus);
        Ok(nes)
    }

    /// Presses the reset button. Memory and bank registers survive.
    pub fn reset(&mut self) {
        self.bus.reset();
        self.cpu.reset(&mut self.bus);
    }

    /// Runs one instruction or interrupt entry; returns its CPU cycles.
    pub fn step(&mut self) -> u32 {
        let before = self.bus.cycles();
        self.cpu.step(&mut self.bus);
        (self.bus.cycles() - before) as u32
    }

    /// Runs until the next picture is complete; returns CPU cycles.
    pub fn run_frame(&mut self) -> u32 {
        let frame = self.bus.ppu.frame();
        let mut cycles = 0;
        while self.bus.ppu.frame() == frame {
            cycles += self.step();
        }
        cycles
    }

    /// Holds the given [`button`]s on the controller in port 0 or 1.
    pub fn set_buttons(&mut self, port: usize, mask: u8) {
        self.bus.set_buttons(port, mask);
    }

    /// Draws the last picture as 256×240 RGBA.
    pub fn render(&self, out: &mut [u8]) {
        let ppu = &self.bus.ppu;
        let lines = out
            .as_chunks_mut::<4>()
            .0
            .as_chunks_mut::<{ ppu::WIDTH }>()
            .0;
        for ((line, pixels), &emphasis) in lines
            .iter_mut()
            .zip(ppu.pixels().as_chunks::<{ ppu::WIDTH }>().0)
            .zip(ppu.emphasis())
        {
            for (out, &color) in line.iter_mut().zip(pixels) {
                *out = palette::rgba(color, emphasis);
            }
        }
    }

    /// Disassembles `count` instructions from the program counter.
    pub fn disassemble(&self, count: usize) -> Vec<disasm::Line> {
        let mut address = self.cpu.pc;
        (0..count)
            .map(|_| {
                let line = disasm::disassemble(address, |addr| self.bus.peek(addr));
                address = address.wrapping_add(line.len.into());
                line
            })
            .collect()
    }

    /// Snapshot of the whole machine, including the picture.
    pub fn save_state(&mut self) -> Vec<u8> {
        let mut out = Vec::new();
        self.save_state_into(&mut out);
        out
    }

    /// Like [`Self::save_state`], replacing the contents of `out`.
    pub fn save_state_into(&mut self, out: &mut Vec<u8>) {
        let mut writer = Writer::new(out, self.bus.cart.fingerprint());
        self.state(&mut writer);
        writer.finish();
    }

    /// Restores a snapshot; on failure the machine is left as it was.
    pub fn load_state(&mut self, data: &[u8]) -> Result<(), StateError> {
        let fingerprint = self.bus.cart.fingerprint();
        let mut reader = Reader::new(data, fingerprint)?;
        let backup = self.save_state();
        self.state(&mut reader);
        let result = reader.finish();
        if result.is_err() {
            let mut reader = Reader::new(&backup, fingerprint)?;
            self.state(&mut reader);
        }
        result
    }

    // The visitor takes `&mut self` in both directions; writing changes nothing.
    fn state(&mut self, io: &mut dyn StateIo) {
        self.cpu.state(io);
        self.bus.state(io);
    }
}
