//! Synthetic cartridges and a console that tests can poke through the bus.
#![allow(dead_code)]

use rustnes_core::Nes;

pub const NMI_COUNT: u16 = 0x10;
pub const IRQ_COUNT: u16 = 0x11;

const WRITE: u16 = 0xff00;
const READ: u16 = 0xff10;
const IDLE: u16 = 0xff40;
const NMI: u16 = 0xff50;
const IRQ: u16 = 0xff60;

/// A cartridge whose every 8 KiB program bank holds the same helper routines
/// at its end, so they are always mapped, and its own number in byte 0. Every
/// 1 KiB graphics bank starts with its number too.
pub struct Rom {
    pub mapper: u8,
    pub flags: u8,
    pub prg: Vec<u8>,
    pub chr: Vec<u8>,
}

impl Rom {
    pub fn new(mapper: u8, prg_16k: usize, chr_8k: usize) -> Self {
        let mut prg = vec![0xea; prg_16k * 0x4000];
        for (number, bank) in prg.chunks_mut(0x2000).enumerate() {
            bank[0] = number as u8;
            let mut put = |addr: u16, code: &[u8]| {
                bank[usize::from(addr & 0x1fff)..][..code.len()].copy_from_slice(code);
            };
            // STX $F0; STY $F1; LDX #0; STA ($F0,X) or LDA ($F0,X). This mode
            // has no dummy access to the target.
            put(WRITE, &[0x86, 0xf0, 0x84, 0xf1, 0xa2, 0, 0x81, 0xf0]);
            put(READ, &[0x86, 0xf0, 0x84, 0xf1, 0xa2, 0, 0xa1, 0xf0]);
            put(IDLE, &[0x4c, 0x40, 0xff]);
            put(NMI, &[0xe6, NMI_COUNT as u8, 0x40]);
            // Counts, then acknowledges the mapper and the sequencer.
            put(
                IRQ,
                &[
                    0x48,
                    0xe6,
                    IRQ_COUNT as u8,
                    0x8d,
                    0x00,
                    0xe0,
                    0xad,
                    0x15,
                    0x40,
                    0x68,
                    0x40,
                ],
            );
            put(0xfffa, &[0x50, 0xff, 0x40, 0xff, 0x60, 0xff]);
        }
        let mut chr = vec![0; chr_8k * 0x2000];
        for (number, bank) in chr.chunks_mut(0x400).enumerate() {
            bank[0] = number as u8;
        }
        Self {
            mapper,
            flags: 0,
            prg,
            chr,
        }
    }

    pub fn flags(mut self, flags: u8) -> Self {
        self.flags = flags;
        self
    }

    /// Places code in an unbanked 32 KiB program.
    pub fn code(mut self, addr: u16, code: &[u8]) -> Self {
        let offset = usize::from(addr) - 0x8000;
        self.prg[offset..][..code.len()].copy_from_slice(code);
        self
    }

    pub fn file(&self) -> Vec<u8> {
        let mut file = b"NES\x1a".to_vec();
        file.extend([
            (self.prg.len() / 0x4000) as u8,
            (self.chr.len() / 0x2000) as u8,
            self.mapper << 4 | self.flags,
            self.mapper & 0xf0,
        ]);
        file.resize(16, 0);
        file.extend(&self.prg);
        file.extend(&self.chr);
        file
    }

    /// Switches the console on and waits until the PPU accepts writes.
    pub fn boot(&self) -> Machine {
        let mut machine = Machine {
            nes: Nes::new(&self.file()).unwrap(),
        };
        machine.frames(2);
        machine
    }
}

pub struct Machine {
    pub nes: Nes,
}

impl Machine {
    pub fn frames(&mut self, count: usize) {
        for _ in 0..count {
            self.nes.run_frame();
        }
    }

    fn call(&mut self, routine: u16, addr: u16, value: u8) -> u8 {
        let saved = self.nes.cpu.clone();
        let cpu = &mut self.nes.cpu;
        cpu.a = value;
        [cpu.x, cpu.y] = addr.to_le_bytes();
        cpu.pc = routine;
        while self.nes.cpu.pc != routine + 8 {
            self.nes.step();
        }
        let result = self.nes.cpu.a;
        let cpu = &mut self.nes.cpu;
        (cpu.a, cpu.x, cpu.y) = (saved.a, saved.x, saved.y);
        (cpu.p, cpu.pc) = (saved.p, saved.pc);
        result
    }

    /// Makes the CPU write one byte.
    pub fn write(&mut self, addr: u16, value: u8) {
        self.call(WRITE, addr, value);
    }

    /// Makes the CPU read one byte.
    pub fn read(&mut self, addr: u16) -> u8 {
        self.call(READ, addr, 0)
    }

    pub fn peek(&self, addr: u16) -> u8 {
        self.nes.bus.peek(addr)
    }

    pub fn vram_address(&mut self, addr: u16) {
        self.write(0x2006, (addr >> 8) as u8);
        self.write(0x2006, addr as u8);
    }

    pub fn vram_write(&mut self, addr: u16, data: &[u8]) {
        self.vram_address(addr);
        for &byte in data {
            self.write(0x2007, byte);
        }
    }

    pub fn vram_peek(&self, addr: u16) -> u8 {
        self.nes.bus.ppu.peek(addr, &self.nes.bus.cart)
    }

    pub fn oam_write(&mut self, index: u8, sprite: [u8; 4]) {
        self.write(0x2003, index * 4);
        for byte in sprite {
            self.write(0x2004, byte);
        }
    }

    /// Steps until `done`, for at most a second.
    pub fn run_until(&mut self, mut done: impl FnMut(&Nes) -> bool) {
        for _ in 0..1_000_000 {
            if done(&self.nes) {
                return;
            }
            self.nes.step();
        }
        panic!("the condition never came true");
    }

    pub fn allow_irq(&mut self) {
        self.nes.cpu.p &= !rustnes_core::cpu::flag::I;
    }

    /// Colour number of a dot in the last picture.
    pub fn pixel(&self, x: usize, y: usize) -> u8 {
        self.nes.bus.ppu.pixels()[y * 256 + x]
    }
}
