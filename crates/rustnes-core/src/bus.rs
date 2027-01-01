//! CPU address space, controllers and the clock that drives PPU and APU.

use crate::apu::Apu;
use crate::cartridge::Cartridge;
use crate::ppu::Ppu;
use crate::state::StateIo;

/// PPU dots that pass in a CPU cycle before the CPU touches the bus.
const DOTS_BEFORE_ACCESS: u8 = 1;
/// Dots that pass after the access before the interrupt lines are sampled.
const DOTS_BEFORE_SAMPLE: u8 = 1;
const DOTS_AFTER_SAMPLE: u8 = 1;

/// Requests that halt the CPU on its next read.
#[derive(Debug, Clone, Default)]
pub(crate) struct Dma {
    pub halt: bool,
    /// The extra cycle that sample DMA waits after the halt.
    pub align: bool,
    pub sample: bool,
    pub sprite_page: Option<u8>,
}

#[derive(Debug, Clone, Default)]
struct Controller {
    buttons: u8,
    shift: u8,
}

pub struct Bus {
    pub ppu: Ppu,
    pub apu: Apu,
    pub cart: Cartridge,
    pub(crate) dma: Dma,
    ram: [u8; 0x800],
    controllers: [Controller; 2],
    strobe: bool,
    /// Last value on the data bus, which unmapped addresses read back.
    open_bus: u8,
    cycles: u64,
    /// The CPU's interrupt inputs as sampled in the last cycle.
    pub(crate) nmi_line: bool,
    pub(crate) irq_line: bool,
}

impl Bus {
    pub(crate) fn new(cart: Cartridge) -> Self {
        Self {
            ppu: Ppu::new(),
            apu: Apu::new(),
            cart,
            dma: Dma::default(),
            ram: [0; 0x800],
            controllers: Default::default(),
            strobe: false,
            open_bus: 0,
            cycles: 0,
            nmi_line: false,
            irq_line: false,
        }
    }

    pub(crate) fn reset(&mut self) {
        self.ppu.reset();
        self.apu.reset();
        self.dma = Dma::default();
    }

    /// CPU cycles since power-on.
    pub fn cycles(&self) -> u64 {
        self.cycles
    }

    pub(crate) fn begin_cycle(&mut self) {
        self.cycles += 1;
        for _ in 0..DOTS_BEFORE_ACCESS {
            self.ppu.tick(&mut self.cart);
        }
        self.apu.tick(self.cycles & 1 == 0);
        if self.apu.dmc.take_request() {
            self.dma.halt = true;
            self.dma.align = true;
            self.dma.sample = true;
        }
    }

    pub(crate) fn end_cycle(&mut self) {
        for _ in 0..DOTS_BEFORE_SAMPLE {
            self.ppu.tick(&mut self.cart);
        }
        self.nmi_line = self.ppu.nmi_line();
        self.irq_line = self.apu.irq_line() || self.cart.irq_line();
        for _ in 0..DOTS_AFTER_SAMPLE {
            self.ppu.tick(&mut self.cart);
        }
    }

    /// Buttons by bit: A, B, Select, Start, Up, Down, Left, Right.
    pub(crate) fn set_buttons(&mut self, port: usize, mask: u8) {
        self.controllers[port].buttons = mask;
    }

    pub(crate) fn read(&mut self, addr: u16) -> u8 {
        let value = match addr {
            0x0000..=0x1fff => self.ram[usize::from(addr & 0x7ff)],
            0x2000..=0x3fff => self.ppu.read_register(addr, &mut self.cart),
            // Inside the CPU, so it does not reach the external bus.
            0x4015 => return self.apu.read_status() | self.open_bus & 0x20,
            0x4016 | 0x4017 => {
                let bit = self.read_controller(usize::from(addr & 1));
                self.open_bus & 0xe0 | bit
            }
            0x4000..=0x5fff => self.open_bus,
            _ => self.cart.cpu_read(addr).unwrap_or(self.open_bus),
        };
        self.open_bus = value;
        value
    }

    fn read_controller(&mut self, port: usize) -> u8 {
        let controller = &mut self.controllers[port];
        if self.strobe {
            controller.shift = controller.buttons;
        }
        let bit = controller.shift & 1;
        controller.shift = controller.shift >> 1 | 0x80;
        bit
    }

    pub(crate) fn write(&mut self, addr: u16, value: u8) {
        self.open_bus = value;
        match addr {
            0x0000..=0x1fff => self.ram[usize::from(addr & 0x7ff)] = value,
            0x2000..=0x3fff => self.ppu.write_register(addr, value, &mut self.cart),
            0x4014 => {
                self.dma.sprite_page = Some(value);
                self.dma.halt = true;
            }
            0x4016 => {
                if self.strobe || value & 1 != 0 {
                    for controller in &mut self.controllers {
                        controller.shift = controller.buttons;
                    }
                }
                self.strobe = value & 1 != 0;
            }
            0x4000..=0x4017 => self.apu.write(addr, value, self.cycles & 1 == 0),
            0x4018..=0x5fff => {}
            _ => self.cart.cpu_write(addr, value, self.cycles),
        }
    }

    /// Reads memory without side effects, for the debugger. I/O registers
    /// read as zero.
    pub fn peek(&self, addr: u16) -> u8 {
        match addr {
            0x0000..=0x1fff => self.ram[usize::from(addr & 0x7ff)],
            0x2000..=0x5fff => 0,
            _ => self.cart.cpu_read(addr).unwrap_or(0),
        }
    }

    pub(crate) fn state(&mut self, io: &mut dyn StateIo) {
        io.bytes(&mut self.ram);
        self.ppu.state(io);
        self.apu.state(io);
        self.cart.state(io);
        for controller in &mut self.controllers {
            io.u8(&mut controller.buttons);
            io.u8(&mut controller.shift);
        }
        io.bool(&mut self.strobe);
        io.u8(&mut self.open_bus);
        io.u64(&mut self.cycles);
        io.bool(&mut self.nmi_line);
        io.bool(&mut self.irq_line);
        io.bool(&mut self.dma.halt);
        io.bool(&mut self.dma.align);
        io.bool(&mut self.dma.sample);
        let mut active = self.dma.sprite_page.is_some();
        let mut page = self.dma.sprite_page.unwrap_or(0);
        io.bool(&mut active);
        io.u8(&mut page);
        self.dma.sprite_page = active.then_some(page);
    }
}
