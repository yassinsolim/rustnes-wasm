//! The 2A03's 6502 core (no decimal mode).
//!
//! Every memory access, including the dummy ones, advances the rest of the
//! machine by one CPU cycle, so cycle counts follow from the bus activity.

use crate::bus::Bus;
use crate::opcodes::{Mnemonic, Mode, OPCODES};
use crate::state::StateIo;

pub mod flag {
    pub const C: u8 = 0x01;
    pub const Z: u8 = 0x02;
    pub const I: u8 = 0x04;
    pub const D: u8 = 0x08;
    /// Only exists in the copies of P pushed on the stack.
    pub const B: u8 = 0x10;
    pub const U: u8 = 0x20;
    pub const V: u8 = 0x40;
    pub const N: u8 = 0x80;
}

const NMI_VECTOR: u16 = 0xfffa;
const RESET_VECTOR: u16 = 0xfffc;
const IRQ_VECTOR: u16 = 0xfffe;
const STACK: u16 = 0x0100;

#[derive(Debug, Clone, Default)]
pub struct Cpu {
    pub a: u8,
    pub x: u8,
    pub y: u8,
    pub sp: u8,
    pub pc: u16,
    /// Status flags; `U` is always set and `B` never is.
    pub p: u8,
    /// Set by a JAM opcode. Only a reset recovers.
    pub jammed: bool,
    nmi_line: bool,
    nmi_pending: bool,
    irq_pending: bool,
    // The pending flags as they were one cycle earlier. The 6502 decides
    // whether to take an interrupt before the last cycle of an instruction.
    nmi_taken: bool,
    irq_taken: bool,
}

impl Cpu {
    pub(crate) fn reset(&mut self, bus: &mut Bus) {
        self.jammed = false;
        self.nmi_line = false;
        self.nmi_pending = false;
        for _ in 0..2 {
            self.read(bus, self.pc);
        }
        for _ in 0..3 {
            self.read(bus, STACK | u16::from(self.sp));
            self.sp = self.sp.wrapping_sub(1);
        }
        self.p |= flag::I | flag::U;
        self.pc = self.read_u16(bus, RESET_VECTOR);
        self.nmi_taken = false;
        self.irq_taken = false;
    }

    /// Runs one instruction or one interrupt sequence.
    pub(crate) fn step(&mut self, bus: &mut Bus) {
        if self.jammed {
            self.read(bus, self.pc);
        } else if self.nmi_taken || self.irq_taken {
            self.read(bus, self.pc);
            self.read(bus, self.pc);
            self.enter_handler(bus, 0);
        } else {
            let opcode = self.fetch(bus);
            self.execute(bus, opcode);
        }
    }

    // ------------------------------------------------------------ bus cycles

    fn end_cycle(&mut self, bus: &mut Bus) {
        bus.end_cycle();
        self.nmi_taken = self.nmi_pending;
        self.nmi_pending |= bus.nmi_line && !self.nmi_line;
        self.nmi_line = bus.nmi_line;
        self.irq_taken = self.irq_pending;
        self.irq_pending = bus.irq_line && self.p & flag::I == 0;
    }

    fn read(&mut self, bus: &mut Bus, addr: u16) -> u8 {
        if bus.dma.halt {
            self.run_dma(bus, addr);
        }
        self.read_cycle(bus, addr)
    }

    fn read_cycle(&mut self, bus: &mut Bus, addr: u16) -> u8 {
        bus.begin_cycle();
        let value = bus.read(addr);
        self.end_cycle(bus);
        value
    }

    fn write(&mut self, bus: &mut Bus, addr: u16, value: u8) {
        bus.begin_cycle();
        bus.write(addr, value);
        self.end_cycle(bus);
    }

    /// Halts the CPU on a read and performs pending sprite and sample DMA.
    /// Reads happen on even cycles and writes on odd ones.
    fn run_dma(&mut self, bus: &mut Bus, addr: u16) {
        bus.dma.halt = false;
        self.read_cycle(bus, addr);
        // The controllers see back-to-back reads as a single one.
        let repeat_read = addr & 0xfffe != 0x4016;
        let mut done = 0u16;
        let mut value = 0;
        while bus.dma.sample || bus.dma.sprite_page.is_some() {
            let waiting = bus.dma.halt || bus.dma.align;
            if bus.dma.halt {
                bus.dma.halt = false;
            } else {
                bus.dma.align = false;
            }
            let get = bus.cycles() & 1 == 0;
            match bus.dma.sprite_page {
                _ if get && bus.dma.sample && !waiting => {
                    bus.dma.sample = false;
                    let sample = self.read_cycle(bus, bus.apu.dmc.address());
                    bus.apu.dmc.feed(sample);
                }
                Some(page) if get => {
                    value = self.read_cycle(bus, u16::from(page) << 8 | done >> 1);
                    done += 1;
                }
                Some(_) if done & 1 == 1 => {
                    self.write(bus, 0x2004, value);
                    done += 1;
                    if done == 512 {
                        bus.dma.sprite_page = None;
                    }
                }
                _ if repeat_read => {
                    self.read_cycle(bus, addr);
                }
                _ => {
                    bus.begin_cycle();
                    self.end_cycle(bus);
                }
            }
        }
    }

    fn fetch(&mut self, bus: &mut Bus) -> u8 {
        let value = self.read(bus, self.pc);
        self.pc = self.pc.wrapping_add(1);
        value
    }

    fn fetch_u16(&mut self, bus: &mut Bus) -> u16 {
        let low = self.fetch(bus);
        u16::from_le_bytes([low, self.fetch(bus)])
    }

    fn read_u16(&mut self, bus: &mut Bus, addr: u16) -> u16 {
        let low = self.read(bus, addr);
        u16::from_le_bytes([low, self.read(bus, addr.wrapping_add(1))])
    }

    /// Reads a pointer without carrying into the high byte of its address.
    fn read_u16_in_page(&mut self, bus: &mut Bus, addr: u16) -> u16 {
        let low = self.read(bus, addr);
        let next = addr & 0xff00 | addr.wrapping_add(1) & 0x00ff;
        u16::from_le_bytes([low, self.read(bus, next)])
    }

    fn push(&mut self, bus: &mut Bus, value: u8) {
        self.write(bus, STACK | u16::from(self.sp), value);
        self.sp = self.sp.wrapping_sub(1);
    }

    fn push_u16(&mut self, bus: &mut Bus, value: u16) {
        let [low, high] = value.to_le_bytes();
        self.push(bus, high);
        self.push(bus, low);
    }

    fn pull(&mut self, bus: &mut Bus) -> u8 {
        self.sp = self.sp.wrapping_add(1);
        self.read(bus, STACK | u16::from(self.sp))
    }

    fn pull_u16(&mut self, bus: &mut Bus) -> u16 {
        let low = self.pull(bus);
        u16::from_le_bytes([low, self.pull(bus)])
    }

    /// Dummy read of the stack before the pointer moves.
    fn peek_stack(&mut self, bus: &mut Bus) {
        self.read(bus, STACK | u16::from(self.sp));
    }

    /// The five cycles shared by BRK, IRQ and NMI. An NMI that arrives in time
    /// takes over the vector of the others.
    fn enter_handler(&mut self, bus: &mut Bus, break_flag: u8) {
        self.push_u16(bus, self.pc);
        let vector = if std::mem::take(&mut self.nmi_pending) {
            NMI_VECTOR
        } else {
            IRQ_VECTOR
        };
        self.push(bus, self.p | break_flag);
        self.p |= flag::I;
        self.pc = self.read_u16(bus, vector);
        // The first instruction of a handler always runs.
        self.nmi_taken = false;
        self.irq_taken = false;
    }

    // ------------------------------------------------------------ addressing

    /// Resolves the operand address. Reads skip the cycle that fixes the high
    /// byte when indexing stays inside the page; `stores` never skip it.
    fn address(&mut self, bus: &mut Bus, mode: Mode, stores: bool) -> u16 {
        match mode {
            Mode::Immediate => {
                let addr = self.pc;
                self.pc = addr.wrapping_add(1);
                addr
            }
            Mode::ZeroPage => self.fetch(bus).into(),
            Mode::ZeroPageX => self.zero_page_indexed(bus, self.x),
            Mode::ZeroPageY => self.zero_page_indexed(bus, self.y),
            Mode::AbsoluteX => {
                let base = self.fetch_u16(bus);
                self.indexed(bus, base, self.x, stores)
            }
            Mode::AbsoluteY => {
                let base = self.fetch_u16(bus);
                self.indexed(bus, base, self.y, stores)
            }
            Mode::IndirectX => {
                let pointer = self.zero_page_indexed(bus, self.x);
                self.read_u16_in_page(bus, pointer)
            }
            Mode::IndirectY => {
                let pointer = self.fetch(bus).into();
                let base = self.read_u16_in_page(bus, pointer);
                self.indexed(bus, base, self.y, stores)
            }
            Mode::Indirect => {
                let pointer = self.fetch_u16(bus);
                self.read_u16_in_page(bus, pointer)
            }
            Mode::Absolute | Mode::Implied | Mode::Accumulator | Mode::Relative => {
                self.fetch_u16(bus)
            }
        }
    }

    fn zero_page_indexed(&mut self, bus: &mut Bus, index: u8) -> u16 {
        let base = self.fetch(bus);
        self.read(bus, base.into());
        base.wrapping_add(index).into()
    }

    fn indexed(&mut self, bus: &mut Bus, base: u16, index: u8, stores: bool) -> u16 {
        let addr = base.wrapping_add(index.into());
        let unfixed = base & 0xff00 | addr & 0x00ff;
        if stores || unfixed != addr {
            self.read(bus, unfixed);
        }
        addr
    }

    // ------------------------------------------------------------- execution

    fn execute(&mut self, bus: &mut Bus, opcode: u8) {
        use Mnemonic::*;
        let op = &OPCODES[usize::from(opcode)];
        match op.mnemonic {
            BPL => self.branch(bus, self.p & flag::N == 0),
            BMI => self.branch(bus, self.p & flag::N != 0),
            BVC => self.branch(bus, self.p & flag::V == 0),
            BVS => self.branch(bus, self.p & flag::V != 0),
            BCC => self.branch(bus, self.p & flag::C == 0),
            BCS => self.branch(bus, self.p & flag::C != 0),
            BNE => self.branch(bus, self.p & flag::Z == 0),
            BEQ => self.branch(bus, self.p & flag::Z != 0),
            JMP => self.pc = self.address(bus, op.mode, false),
            JSR => {
                let low = self.fetch(bus);
                self.peek_stack(bus);
                self.push_u16(bus, self.pc);
                self.pc = u16::from_le_bytes([low, self.fetch(bus)]);
            }
            BRK => {
                self.fetch(bus);
                self.enter_handler(bus, flag::B);
            }
            JAM => {
                self.pc = self.pc.wrapping_sub(1);
                self.jammed = true;
            }
            STA | STX | STY | SAX | SHA | SHX | SHY | TAS => self.store(bus, op.mnemonic, op.mode),
            ASL | LSR | ROL | ROR | INC | DEC | SLO | RLA | SRE | RRA | DCP | ISC => {
                self.modify(bus, op.mnemonic, op.mode);
            }
            _ if op.mode == Mode::Implied => {
                self.read(bus, self.pc);
                self.implied(bus, op.mnemonic);
            }
            _ => {
                let addr = self.address(bus, op.mode, false);
                let value = self.read(bus, addr);
                self.operate(op.mnemonic, value);
            }
        }
    }

    fn branch(&mut self, bus: &mut Bus, taken: bool) {
        let offset = self.fetch(bus) as i8;
        if !taken {
            return;
        }
        // A taken branch that stays in its page does not look for interrupts
        // in its last cycle.
        if self.irq_pending && !self.irq_taken {
            self.irq_pending = false;
        }
        self.read(bus, self.pc);
        let target = self.pc.wrapping_add_signed(offset.into());
        let unfixed = self.pc & 0xff00 | target & 0x00ff;
        if unfixed != target {
            self.read(bus, unfixed);
        }
        self.pc = target;
    }

    fn store(&mut self, bus: &mut Bus, mnemonic: Mnemonic, mode: Mode) {
        use Mnemonic::*;
        let mut addr = self.address(bus, mode, true);
        let value = match mnemonic {
            STA => self.a,
            STX => self.x,
            STY => self.y,
            SAX => self.a & self.x,
            _ => {
                // These AND the register with the high byte of the base address
                // plus one, and a page crossing corrupts the target address.
                let (register, index) = match mnemonic {
                    SHX => (self.x, self.y),
                    SHY => (self.y, self.x),
                    SHA => (self.a & self.x, self.y),
                    _ => {
                        self.sp = self.a & self.x;
                        (self.sp, self.y)
                    }
                };
                let base = addr.wrapping_sub(index.into());
                let value = register & (base >> 8).wrapping_add(1) as u8;
                if base & 0xff00 != addr & 0xff00 {
                    addr = u16::from(value) << 8 | addr & 0x00ff;
                }
                value
            }
        };
        self.write(bus, addr, value);
    }

    fn modify(&mut self, bus: &mut Bus, mnemonic: Mnemonic, mode: Mode) {
        use Mnemonic::*;
        if mode == Mode::Accumulator {
            self.read(bus, self.pc);
            self.a = self.shift(mnemonic, self.a);
            return;
        }
        let addr = self.address(bus, mode, true);
        let old = self.read(bus, addr);
        self.write(bus, addr, old);
        let new = match mnemonic {
            INC | ISC => old.wrapping_add(1),
            DEC | DCP => old.wrapping_sub(1),
            SLO => self.shift(ASL, old),
            RLA => self.shift(ROL, old),
            SRE => self.shift(LSR, old),
            RRA => self.shift(ROR, old),
            _ => self.shift(mnemonic, old),
        };
        match mnemonic {
            INC | DEC => self.set_nz(new),
            ISC => self.add(!new),
            DCP => self.compare(self.a, new),
            SLO => self.operate(ORA, new),
            RLA => self.operate(AND, new),
            SRE => self.operate(EOR, new),
            RRA => self.add(new),
            _ => {}
        }
        self.write(bus, addr, new);
    }

    fn implied(&mut self, bus: &mut Bus, mnemonic: Mnemonic) {
        use Mnemonic::*;
        match mnemonic {
            CLC => self.p &= !flag::C,
            SEC => self.p |= flag::C,
            CLI => self.p &= !flag::I,
            SEI => self.p |= flag::I,
            CLD => self.p &= !flag::D,
            SED => self.p |= flag::D,
            CLV => self.p &= !flag::V,
            TAX => self.x = self.nz(self.a),
            TAY => self.y = self.nz(self.a),
            TXA => self.a = self.nz(self.x),
            TYA => self.a = self.nz(self.y),
            TSX => self.x = self.nz(self.sp),
            TXS => self.sp = self.x,
            INX => self.x = self.nz(self.x.wrapping_add(1)),
            INY => self.y = self.nz(self.y.wrapping_add(1)),
            DEX => self.x = self.nz(self.x.wrapping_sub(1)),
            DEY => self.y = self.nz(self.y.wrapping_sub(1)),
            PHA => self.push(bus, self.a),
            PHP => self.push(bus, self.p | flag::B),
            PLA => {
                self.peek_stack(bus);
                let value = self.pull(bus);
                self.a = self.nz(value);
            }
            PLP => {
                self.peek_stack(bus);
                self.pull_status(bus);
            }
            RTS => {
                self.peek_stack(bus);
                self.pc = self.pull_u16(bus);
                self.fetch(bus);
            }
            RTI => {
                self.peek_stack(bus);
                self.pull_status(bus);
                self.pc = self.pull_u16(bus);
            }
            _ => {} // NOP
        }
    }

    fn pull_status(&mut self, bus: &mut Bus) {
        self.p = self.pull(bus) & !flag::B | flag::U;
    }

    /// Instructions that read a value and change only registers.
    fn operate(&mut self, mnemonic: Mnemonic, value: u8) {
        use Mnemonic::*;
        match mnemonic {
            LDA => self.a = self.nz(value),
            LDX => self.x = self.nz(value),
            LDY => self.y = self.nz(value),
            AND => self.a = self.nz(self.a & value),
            ORA => self.a = self.nz(self.a | value),
            EOR => self.a = self.nz(self.a ^ value),
            ADC => self.add(value),
            SBC => self.add(!value),
            CMP => self.compare(self.a, value),
            CPX => self.compare(self.x, value),
            CPY => self.compare(self.y, value),
            BIT => {
                self.set(flag::Z, self.a & value == 0);
                self.p = self.p & 0x3f | value & 0xc0;
            }
            LAX => {
                self.a = self.nz(value);
                self.x = value;
            }
            LAS => {
                self.sp &= value;
                self.a = self.nz(self.sp);
                self.x = self.sp;
            }
            ANC => {
                self.a = self.nz(self.a & value);
                self.set(flag::C, self.a & 0x80 != 0);
            }
            ALR => self.a = self.shift(LSR, self.a & value),
            ARR => {
                self.a = self.shift(ROR, self.a & value);
                self.set(flag::C, self.a & 0x40 != 0);
                self.set(flag::V, (self.a >> 6 ^ self.a >> 5) & 1 != 0);
            }
            SBX => {
                let both = self.a & self.x;
                self.compare(both, value);
                self.x = both.wrapping_sub(value);
            }
            // The analogue "magic" of these two differs between chips; on most
            // consoles the register reads as ones.
            LXA => {
                self.a = self.nz(value);
                self.x = value;
            }
            XAA => self.a = self.nz(self.x & value),
            _ => {} // NOP with an operand
        }
    }

    fn shift(&mut self, mnemonic: Mnemonic, value: u8) -> u8 {
        use Mnemonic::*;
        let carry = self.p & flag::C;
        let (result, out) = match mnemonic {
            ASL => (value << 1, value >> 7),
            ROL => (value << 1 | carry, value >> 7),
            LSR => (value >> 1, value & 1),
            _ => (value >> 1 | carry << 7, value & 1),
        };
        self.set(flag::C, out != 0);
        self.nz(result)
    }

    fn add(&mut self, value: u8) {
        let sum = u16::from(self.a) + u16::from(value) + u16::from(self.p & flag::C);
        let result = sum as u8;
        self.set(flag::C, sum > 0xff);
        self.set(flag::V, (self.a ^ result) & (value ^ result) & 0x80 != 0);
        self.a = self.nz(result);
    }

    fn compare(&mut self, register: u8, value: u8) {
        self.set(flag::C, register >= value);
        self.set_nz(register.wrapping_sub(value));
    }

    fn set(&mut self, flag: u8, on: bool) {
        if on {
            self.p |= flag;
        } else {
            self.p &= !flag;
        }
    }

    fn set_nz(&mut self, value: u8) {
        self.set(flag::Z, value == 0);
        self.set(flag::N, value & 0x80 != 0);
    }

    fn nz(&mut self, value: u8) -> u8 {
        self.set_nz(value);
        value
    }

    pub(crate) fn state(&mut self, io: &mut dyn StateIo) {
        for register in [
            &mut self.a,
            &mut self.x,
            &mut self.y,
            &mut self.sp,
            &mut self.p,
        ] {
            io.u8(register);
        }
        io.u16(&mut self.pc);
        for latch in [
            &mut self.jammed,
            &mut self.nmi_line,
            &mut self.nmi_pending,
            &mut self.irq_pending,
            &mut self.nmi_taken,
            &mut self.irq_taken,
        ] {
            io.bool(latch);
        }
    }
}
