//! The 6502 opcode table, shared by the CPU, the disassembler and the
//! assembler in `rustnes-roms`.

/// How an instruction finds its operand.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Implied,
    Accumulator,
    Immediate,
    ZeroPage,
    ZeroPageX,
    ZeroPageY,
    Absolute,
    AbsoluteX,
    AbsoluteY,
    /// `JMP ($1234)`
    Indirect,
    /// `LDA ($12,X)`
    IndirectX,
    /// `LDA ($12),Y`
    IndirectY,
    Relative,
}

impl Mode {
    /// Length of the whole instruction in bytes.
    pub const fn instruction_len(self) -> u8 {
        match self {
            Self::Implied | Self::Accumulator => 1,
            Self::Absolute | Self::AbsoluteX | Self::AbsoluteY | Self::Indirect => 3,
            _ => 2,
        }
    }
}

macro_rules! mnemonics {
    ($($name:ident)*) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        pub enum Mnemonic { $($name),* }

        impl Mnemonic {
            pub const fn name(self) -> &'static str {
                match self { $(Self::$name => stringify!($name)),* }
            }

            /// Finds a mnemonic by its upper-case name.
            pub fn parse(name: &str) -> Option<Self> {
                match name { $(stringify!($name) => Some(Self::$name),)* _ => None }
            }
        }
    };
}

#[rustfmt::skip]
mnemonics! {
    ADC AND ASL BCC BCS BEQ BIT BMI BNE BPL BRK BVC BVS CLC CLD CLI CLV CMP CPX
    CPY DEC DEX DEY EOR INC INX INY JMP JSR LDA LDX LDY LSR NOP ORA PHA PHP PLA
    PLP ROL ROR RTI RTS SBC SEC SED SEI STA STX STY TAX TAY TSX TXA TXS TYA
    ALR ANC ARR DCP ISC JAM LAS LAX LXA RLA RRA SAX SBX SHA SHX SHY SLO SRE TAS
    XAA
}

#[derive(Debug, Clone, Copy)]
pub struct Opcode {
    pub mnemonic: Mnemonic,
    pub mode: Mode,
    /// False for the undocumented opcodes.
    pub official: bool,
}

const fn o(mnemonic: Mnemonic, mode: Mode) -> Opcode {
    Opcode {
        mnemonic,
        mode,
        official: true,
    }
}

const fn u(mnemonic: Mnemonic, mode: Mode) -> Opcode {
    Opcode {
        mnemonic,
        mode,
        official: false,
    }
}

use Mnemonic::*;
use Mode::{
    Absolute as Abs, AbsoluteX as AbX, AbsoluteY as AbY, Accumulator as Acc, Immediate as Imm,
    Implied as Imp, Indirect as Ind, IndirectX as InX, IndirectY as InY, Relative as Rel,
    ZeroPage as Zp, ZeroPageX as ZpX, ZeroPageY as ZpY,
};

#[rustfmt::skip]
pub static OPCODES: [Opcode; 256] = [
    // 00
    o(BRK, Imp), o(ORA, InX), u(JAM, Imp), u(SLO, InX), u(NOP, Zp),  o(ORA, Zp),  o(ASL, Zp),  u(SLO, Zp),
    o(PHP, Imp), o(ORA, Imm), o(ASL, Acc), u(ANC, Imm), u(NOP, Abs), o(ORA, Abs), o(ASL, Abs), u(SLO, Abs),
    // 10
    o(BPL, Rel), o(ORA, InY), u(JAM, Imp), u(SLO, InY), u(NOP, ZpX), o(ORA, ZpX), o(ASL, ZpX), u(SLO, ZpX),
    o(CLC, Imp), o(ORA, AbY), u(NOP, Imp), u(SLO, AbY), u(NOP, AbX), o(ORA, AbX), o(ASL, AbX), u(SLO, AbX),
    // 20
    o(JSR, Abs), o(AND, InX), u(JAM, Imp), u(RLA, InX), o(BIT, Zp),  o(AND, Zp),  o(ROL, Zp),  u(RLA, Zp),
    o(PLP, Imp), o(AND, Imm), o(ROL, Acc), u(ANC, Imm), o(BIT, Abs), o(AND, Abs), o(ROL, Abs), u(RLA, Abs),
    // 30
    o(BMI, Rel), o(AND, InY), u(JAM, Imp), u(RLA, InY), u(NOP, ZpX), o(AND, ZpX), o(ROL, ZpX), u(RLA, ZpX),
    o(SEC, Imp), o(AND, AbY), u(NOP, Imp), u(RLA, AbY), u(NOP, AbX), o(AND, AbX), o(ROL, AbX), u(RLA, AbX),
    // 40
    o(RTI, Imp), o(EOR, InX), u(JAM, Imp), u(SRE, InX), u(NOP, Zp),  o(EOR, Zp),  o(LSR, Zp),  u(SRE, Zp),
    o(PHA, Imp), o(EOR, Imm), o(LSR, Acc), u(ALR, Imm), o(JMP, Abs), o(EOR, Abs), o(LSR, Abs), u(SRE, Abs),
    // 50
    o(BVC, Rel), o(EOR, InY), u(JAM, Imp), u(SRE, InY), u(NOP, ZpX), o(EOR, ZpX), o(LSR, ZpX), u(SRE, ZpX),
    o(CLI, Imp), o(EOR, AbY), u(NOP, Imp), u(SRE, AbY), u(NOP, AbX), o(EOR, AbX), o(LSR, AbX), u(SRE, AbX),
    // 60
    o(RTS, Imp), o(ADC, InX), u(JAM, Imp), u(RRA, InX), u(NOP, Zp),  o(ADC, Zp),  o(ROR, Zp),  u(RRA, Zp),
    o(PLA, Imp), o(ADC, Imm), o(ROR, Acc), u(ARR, Imm), o(JMP, Ind), o(ADC, Abs), o(ROR, Abs), u(RRA, Abs),
    // 70
    o(BVS, Rel), o(ADC, InY), u(JAM, Imp), u(RRA, InY), u(NOP, ZpX), o(ADC, ZpX), o(ROR, ZpX), u(RRA, ZpX),
    o(SEI, Imp), o(ADC, AbY), u(NOP, Imp), u(RRA, AbY), u(NOP, AbX), o(ADC, AbX), o(ROR, AbX), u(RRA, AbX),
    // 80
    u(NOP, Imm), o(STA, InX), u(NOP, Imm), u(SAX, InX), o(STY, Zp),  o(STA, Zp),  o(STX, Zp),  u(SAX, Zp),
    o(DEY, Imp), u(NOP, Imm), o(TXA, Imp), u(XAA, Imm), o(STY, Abs), o(STA, Abs), o(STX, Abs), u(SAX, Abs),
    // 90
    o(BCC, Rel), o(STA, InY), u(JAM, Imp), u(SHA, InY), o(STY, ZpX), o(STA, ZpX), o(STX, ZpY), u(SAX, ZpY),
    o(TYA, Imp), o(STA, AbY), o(TXS, Imp), u(TAS, AbY), u(SHY, AbX), o(STA, AbX), u(SHX, AbY), u(SHA, AbY),
    // A0
    o(LDY, Imm), o(LDA, InX), o(LDX, Imm), u(LAX, InX), o(LDY, Zp),  o(LDA, Zp),  o(LDX, Zp),  u(LAX, Zp),
    o(TAY, Imp), o(LDA, Imm), o(TAX, Imp), u(LXA, Imm), o(LDY, Abs), o(LDA, Abs), o(LDX, Abs), u(LAX, Abs),
    // B0
    o(BCS, Rel), o(LDA, InY), u(JAM, Imp), u(LAX, InY), o(LDY, ZpX), o(LDA, ZpX), o(LDX, ZpY), u(LAX, ZpY),
    o(CLV, Imp), o(LDA, AbY), o(TSX, Imp), u(LAS, AbY), o(LDY, AbX), o(LDA, AbX), o(LDX, AbY), u(LAX, AbY),
    // C0
    o(CPY, Imm), o(CMP, InX), u(NOP, Imm), u(DCP, InX), o(CPY, Zp),  o(CMP, Zp),  o(DEC, Zp),  u(DCP, Zp),
    o(INY, Imp), o(CMP, Imm), o(DEX, Imp), u(SBX, Imm), o(CPY, Abs), o(CMP, Abs), o(DEC, Abs), u(DCP, Abs),
    // D0
    o(BNE, Rel), o(CMP, InY), u(JAM, Imp), u(DCP, InY), u(NOP, ZpX), o(CMP, ZpX), o(DEC, ZpX), u(DCP, ZpX),
    o(CLD, Imp), o(CMP, AbY), u(NOP, Imp), u(DCP, AbY), u(NOP, AbX), o(CMP, AbX), o(DEC, AbX), u(DCP, AbX),
    // E0
    o(CPX, Imm), o(SBC, InX), u(NOP, Imm), u(ISC, InX), o(CPX, Zp),  o(SBC, Zp),  o(INC, Zp),  u(ISC, Zp),
    o(INX, Imp), o(SBC, Imm), o(NOP, Imp), u(SBC, Imm), o(CPX, Abs), o(SBC, Abs), o(INC, Abs), u(ISC, Abs),
    // F0
    o(BEQ, Rel), o(SBC, InY), u(JAM, Imp), u(ISC, InY), u(NOP, ZpX), o(SBC, ZpX), o(INC, ZpX), u(ISC, ZpX),
    o(SED, Imp), o(SBC, AbY), u(NOP, Imp), u(ISC, AbY), u(NOP, AbX), o(SBC, AbX), o(INC, AbX), u(ISC, AbX),
];

/// Finds the documented opcode for an instruction.
pub fn encode(mnemonic: Mnemonic, mode: Mode) -> Option<u8> {
    OPCODES
        .iter()
        .position(|op| op.official && op.mnemonic == mnemonic && op.mode == mode)
        .map(|index| index as u8)
}
