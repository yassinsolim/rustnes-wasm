//! 6502 disassembler.

use crate::opcodes::{Mode, OPCODES};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Line {
    pub address: u16,
    pub bytes: [u8; 3],
    pub len: u8,
    /// Undocumented opcodes start with `*`.
    pub text: String,
}

/// Decodes the instruction at `address`, reading memory through `peek`.
pub fn disassemble(address: u16, peek: impl Fn(u16) -> u8) -> Line {
    let mut bytes = [0, 1, 2].map(|i| peek(address.wrapping_add(i)));
    let op = &OPCODES[usize::from(bytes[0])];
    let len = op.mode.instruction_len();
    bytes[usize::from(len)..].fill(0);
    let byte = bytes[1];
    let word = u16::from_le_bytes([bytes[1], bytes[2]]);
    let operand = match op.mode {
        Mode::Implied => String::new(),
        Mode::Accumulator => " A".into(),
        Mode::Immediate => format!(" #${byte:02X}"),
        Mode::ZeroPage => format!(" ${byte:02X}"),
        Mode::ZeroPageX => format!(" ${byte:02X},X"),
        Mode::ZeroPageY => format!(" ${byte:02X},Y"),
        Mode::Absolute => format!(" ${word:04X}"),
        Mode::AbsoluteX => format!(" ${word:04X},X"),
        Mode::AbsoluteY => format!(" ${word:04X},Y"),
        Mode::Indirect => format!(" (${word:04X})"),
        Mode::IndirectX => format!(" (${byte:02X},X)"),
        Mode::IndirectY => format!(" (${byte:02X}),Y"),
        Mode::Relative => {
            let target = address
                .wrapping_add(2)
                .wrapping_add_signed((byte as i8).into());
            format!(" ${target:04X}")
        }
    };
    let mark = if op.official { "" } else { "*" };
    Line {
        address,
        bytes,
        len,
        text: format!("{mark}{}{operand}", op.mnemonic.name()),
    }
}
