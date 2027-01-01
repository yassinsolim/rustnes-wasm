//! Two-pass 6502 assembler.
//!
//! ```text
//! COUNT = 4                 ; constants
//! .zp                       ; segments: .zp, .ram, .code
//! timer: .res 1             ; reserves memory
//! .code
//! start:  ldx #COUNT
//! @loop:  dex               ; labels with @ belong to the last plain label
//!         bne @loop
//!         .byte 1, $ff, %11, 'A', <start, >start
//!         .word start
//!         .text "HELLO"
//!         .bigtop "HI"      ; upper and lower halves of double-size letters
//!         .bigbot "HI"
//!         .notes "A2 . C#3" ; note numbers, a dot is 0
//!         .periods          ; timer values of all notes: low bytes, high bytes
//!         .sine 64, 40      ; one signed period: steps, amplitude
//!         .vectors nmi, reset, irq
//! ```

use rustnes_core::apu::CPU_HZ;
use rustnes_core::opcodes::{Mnemonic, Mode, encode};
use std::collections::HashMap;
use std::fmt;

pub type Symbols = HashMap<String, i32>;

/// Size of the program ROM, mapped up to $FFFF.
pub const PRG_LEN: usize = 0x4000;
const PRG_START: usize = 0x10000 - PRG_LEN;
const VECTORS: usize = 0xfffa;
const ZP_START: usize = 0x0000;
/// $0100 is the stack and $0200 the sprite buffer.
const RAM_START: usize = 0x0300;
const RAM_END: usize = 0x0800;

/// Notes run from A1 (55 Hz), the lowest that the pulse timers reach, to B6.
const NOTE_COUNT: i32 = 63;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AsmError {
    /// Line within its source file, from 1.
    pub line: usize,
    pub message: String,
}

impl fmt::Display for AsmError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "line {}: {}", self.line, self.message)
    }
}

impl std::error::Error for AsmError {}

type Result<T> = std::result::Result<T, String>;

/// Assembles the sources as one program and returns the program ROM.
pub fn assemble(sources: &[&str], predefined: &Symbols) -> std::result::Result<Vec<u8>, AsmError> {
    let mut asm = Assembler {
        symbols: predefined.clone(),
        prg: vec![0xff; PRG_LEN],
        absolute: Vec::new(),
        last_pass: false,
        scope: String::new(),
        segment: Segment::Code,
        at: [0; 3],
        operands: 0,
    };
    for last_pass in [false, true] {
        asm.last_pass = last_pass;
        asm.scope.clear();
        asm.segment = Segment::Code;
        asm.at = [ZP_START, RAM_START, PRG_START];
        asm.operands = 0;
        for source in sources {
            for (index, line) in source.lines().enumerate() {
                asm.line(line).map_err(|message| AsmError {
                    line: index + 1,
                    message,
                })?;
            }
        }
    }
    Ok(asm.prg)
}

#[derive(Clone, Copy)]
enum Segment {
    Zp,
    Ram,
    Code,
}

struct Assembler {
    symbols: Symbols,
    prg: Vec<u8>,
    /// For each operand that could be in the zero page, whether the first
    /// pass had to assume that it is not.
    absolute: Vec<bool>,
    last_pass: bool,
    /// Last plain label, which qualifies the local ones.
    scope: String,
    segment: Segment,
    at: [usize; 3],
    operands: usize,
}

impl Assembler {
    fn here(&mut self) -> &mut usize {
        &mut self.at[self.segment as usize]
    }

    fn line(&mut self, line: &str) -> Result<()> {
        let mut rest = strip_comment(line).trim();
        if let Some((name, value)) = rest.split_once('=')
            && is_name(name.trim())
        {
            let value = self.constant(value)?;
            return self.define(name.trim(), value);
        }
        if let Some((name, tail)) = rest.split_once(':')
            && is_name(name.trim())
        {
            let name = name.trim();
            if !name.starts_with('@') {
                self.scope = name.to_owned();
            }
            let here = *self.here() as i32;
            self.define(&self.qualify(name), here)?;
            rest = tail.trim();
        }
        if rest.is_empty() {
            return Ok(());
        }
        let (word, operand) = rest.split_once(char::is_whitespace).unwrap_or((rest, ""));
        let operand = operand.trim();
        match word.strip_prefix('.') {
            Some(directive) => self.directive(directive, operand),
            None => self.instruction(word, operand),
        }
    }

    fn qualify(&self, name: &str) -> String {
        if name.starts_with('@') {
            format!("{}{name}", self.scope)
        } else {
            name.to_owned()
        }
    }

    fn define(&mut self, name: &str, value: i32) -> Result<()> {
        match self.symbols.insert(name.to_owned(), value) {
            Some(_) if !self.last_pass => Err(format!("{name} is defined twice")),
            Some(old) if old != value => Err(format!("{name} moved between passes")),
            _ => Ok(()),
        }
    }

    fn emit(&mut self, byte: u8) -> Result<()> {
        let Segment::Code = self.segment else {
            return Err("only .res may be used outside .code".into());
        };
        let here = self.here();
        let at = *here;
        *here += 1;
        if at >= VECTORS {
            return Err("program is too long".into());
        }
        self.prg[at - PRG_START] = byte;
        Ok(())
    }

    // --------------------------------------------------------- directives

    fn directive(&mut self, name: &str, operand: &str) -> Result<()> {
        match name {
            "zp" => self.segment = Segment::Zp,
            "ram" => self.segment = Segment::Ram,
            "code" => self.segment = Segment::Code,
            "res" => {
                let size = usize::try_from(self.constant(operand)?)
                    .map_err(|_| "size is negative".to_owned())?;
                let end = match self.segment {
                    Segment::Zp => 0x100,
                    Segment::Ram => RAM_END,
                    Segment::Code => VECTORS,
                };
                *self.here() += size;
                if *self.here() > end {
                    return Err("segment is full".into());
                }
            }
            "byte" => {
                for item in operand.split(',') {
                    let value = self.value(item)?;
                    self.emit(byte(value)?)?;
                }
            }
            "word" => {
                for item in operand.split(',') {
                    for byte in word(self.value(item)?)?.to_le_bytes() {
                        self.emit(byte)?;
                    }
                }
            }
            "text" => {
                for byte in quoted(operand)?.bytes() {
                    self.emit(byte)?;
                }
            }
            "bigtop" => self.big_text(operand, 0)?,
            "bigbot" => self.big_text(operand, 2)?,
            "notes" => {
                for token in quoted(operand)?.split_whitespace() {
                    self.emit(if token == "." { 0 } else { note(token)? })?;
                }
            }
            "periods" => {
                let periods: Vec<[u8; 2]> = (0..NOTE_COUNT)
                    .map(|i| {
                        let frequency = 55.0 * (f64::from(i) / 12.0).exp2();
                        let period = f64::from(CPU_HZ) / (16.0 * frequency) - 1.0;
                        (period.round() as u16).to_le_bytes()
                    })
                    .collect();
                for half in 0..2 {
                    for period in &periods {
                        self.emit(period[half])?;
                    }
                }
            }
            "sine" => {
                let (steps, amplitude) = operand
                    .split_once(',')
                    .ok_or("expected steps and amplitude")?;
                let (steps, amplitude) = (self.constant(steps)?, self.constant(amplitude)?);
                for i in 0..steps {
                    let angle = f64::from(i) / f64::from(steps) * std::f64::consts::TAU;
                    let value = (angle.sin() * f64::from(amplitude)).round();
                    self.emit(byte(value as i32)?)?;
                }
            }
            "vectors" => {
                let mut at = VECTORS - PRG_START;
                for item in operand.split(',') {
                    let target = word(self.value(item)?)?;
                    self.prg
                        .get_mut(at..at + 2)
                        .ok_or("there are only three vectors")?
                        .copy_from_slice(&target.to_le_bytes());
                    at += 2;
                }
            }
            _ => return Err(format!("unknown directive .{name}")),
        }
        Ok(())
    }

    fn big_text(&mut self, operand: &str, row: u8) -> Result<()> {
        for letter in quoted(operand)?.chars() {
            let [left, right] = if letter == ' ' {
                [b' '; 2]
            } else {
                let base = self
                    .symbols
                    .get(&format!("BIG_{letter}"))
                    .ok_or_else(|| format!("no big letter {letter}"))?;
                [*base as u8 + row, *base as u8 + row + 1]
            };
            self.emit(left)?;
            self.emit(right)?;
        }
        Ok(())
    }

    // ------------------------------------------------------- instructions

    fn instruction(&mut self, word: &str, operand: &str) -> Result<()> {
        let mnemonic = Mnemonic::parse(&word.to_ascii_uppercase())
            .ok_or_else(|| format!("unknown instruction {word}"))?;
        let (mode, expression) = self.addressing(mnemonic, operand)?;
        let opcode = encode(mnemonic, mode)
            .ok_or_else(|| format!("{word} does not support this addressing mode"))?;
        let next = *self.here() as i32 + i32::from(mode.instruction_len());
        self.emit(opcode)?;
        if mode.instruction_len() == 1 {
            return Ok(());
        }
        let value = self.value(expression)?;
        if mode == Mode::Relative {
            let offset = if self.last_pass { value - next } else { 0 };
            let offset = i8::try_from(offset)
                .map_err(|_| format!("branch target is {offset} bytes away"))?;
            self.emit(offset as u8)
        } else if mode.instruction_len() == 2 {
            self.emit(byte(value)?)
        } else {
            let [low, high] = word_bytes(value)?;
            self.emit(low)?;
            self.emit(high)
        }
    }

    fn addressing<'a>(&mut self, mnemonic: Mnemonic, operand: &'a str) -> Result<(Mode, &'a str)> {
        let has = |mode| encode(mnemonic, mode).is_some();
        if operand.is_empty() || operand.eq_ignore_ascii_case("a") {
            let mode = if has(Mode::Accumulator) {
                Mode::Accumulator
            } else {
                Mode::Implied
            };
            return Ok((mode, ""));
        }
        if let Some(expression) = operand.strip_prefix('#') {
            return Ok((Mode::Immediate, expression));
        }
        if has(Mode::Relative) {
            return Ok((Mode::Relative, operand));
        }
        let (base, index) = match operand.rsplit_once(',') {
            Some((base, index)) => (base.trim(), index.trim().to_ascii_uppercase()),
            None => (operand, String::new()),
        };
        if let Some(inner) = base.strip_prefix('(') {
            if index == "X)" {
                return Ok((Mode::IndirectX, inner));
            }
            if let Some(inner) = inner.strip_suffix(')') {
                if index == "Y" {
                    return Ok((Mode::IndirectY, inner));
                }
                if index.is_empty() && has(Mode::Indirect) {
                    return Ok((Mode::Indirect, inner));
                }
            }
        }
        let (short, long) = match index.as_str() {
            "" => (Mode::ZeroPage, Mode::Absolute),
            "X" => (Mode::ZeroPageX, Mode::AbsoluteX),
            "Y" => (Mode::ZeroPageY, Mode::AbsoluteY),
            _ => return Err(format!("cannot index by {index}")),
        };
        if !has(short) {
            return Ok((long, base));
        }
        if !self.last_pass {
            let fits = self.lookup(base)?.is_some_and(|v| (0..0x100).contains(&v));
            self.absolute.push(!fits);
        }
        let absolute = self.absolute[self.operands];
        self.operands += 1;
        Ok((if absolute && has(long) { long } else { short }, base))
    }

    // -------------------------------------------------------- expressions

    /// Evaluates an expression; `None` while it has unknown symbols.
    fn lookup(&self, text: &str) -> Result<Option<i32>> {
        let mut parser = Parser {
            rest: text.trim(),
            assembler: self,
            unknown: None,
        };
        let value = parser.binary(0)?;
        if !parser.rest.is_empty() {
            return Err(format!("unexpected {:?}", parser.rest));
        }
        match parser.unknown {
            Some(name) if self.last_pass => Err(format!("{name} is not defined")),
            Some(_) => Ok(None),
            None => Ok(Some(value)),
        }
    }

    /// Like [`Self::lookup`] with 0 for what the first pass cannot know yet.
    fn value(&self, text: &str) -> Result<i32> {
        Ok(self.lookup(text)?.unwrap_or(0))
    }

    fn constant(&self, text: &str) -> Result<i32> {
        self.lookup(text)?
            .ok_or_else(|| format!("{} must be known here", text.trim()))
    }
}

struct Parser<'a> {
    rest: &'a str,
    assembler: &'a Assembler,
    unknown: Option<String>,
}

impl Parser<'_> {
    fn binary(&mut self, level: usize) -> Result<i32> {
        /// Operators from the loosest to the tightest.
        const LEVELS: [&[&str]; 5] = [&["|"], &["&"], &["<<", ">>"], &["+", "-"], &["*", "/"]];
        let Some(operators) = LEVELS.get(level) else {
            return self.unary();
        };
        let mut left = self.binary(level + 1)?;
        while let Some(operator) = operators.iter().find(|op| self.rest.starts_with(**op)) {
            self.skip(operator.len());
            let right = self.binary(level + 1)?;
            left = match *operator {
                "|" => left | right,
                "&" => left & right,
                "<<" => left << (right & 31),
                ">>" => left >> (right & 31),
                "+" => left + right,
                "-" => left - right,
                "*" => left * right,
                _ if right == 0 => return Err("division by zero".into()),
                _ => left / right,
            };
        }
        Ok(left)
    }

    fn unary(&mut self) -> Result<i32> {
        match self.rest.chars().next() {
            Some('-') => {
                self.skip(1);
                Ok(-self.unary()?)
            }
            Some('<') => {
                self.skip(1);
                Ok(self.unary()? & 0xff)
            }
            Some('>') => {
                self.skip(1);
                Ok(self.unary()? >> 8 & 0xff)
            }
            Some('(') => {
                self.skip(1);
                let value = self.binary(0)?;
                if !self.rest.starts_with(')') {
                    return Err("missing )".into());
                }
                self.skip(1);
                Ok(value)
            }
            Some('\'') => {
                let mut letters = self.rest[1..].chars();
                match (letters.next(), letters.next()) {
                    (Some(letter), Some('\'')) if letter.is_ascii() => {
                        self.skip(3);
                        Ok(letter as i32)
                    }
                    _ => Err("expected a character in quotes".into()),
                }
            }
            Some('$') => self.number(1, 16),
            Some('%') => self.number(1, 2),
            Some('0'..='9') => self.number(0, 10),
            Some(c) if is_name_char(c) => {
                let end = self.rest.find(|c| !is_name_char(c));
                let name = &self.rest[..end.unwrap_or(self.rest.len())];
                let name = self.assembler.qualify(name);
                self.skip(end.unwrap_or(self.rest.len()));
                match self.assembler.symbols.get(&name) {
                    Some(value) => Ok(*value),
                    None => {
                        self.unknown = Some(name);
                        Ok(0)
                    }
                }
            }
            _ => Err("expected a value".into()),
        }
    }

    fn number(&mut self, prefix: usize, radix: u32) -> Result<i32> {
        let digits = &self.rest[prefix..];
        let end = digits
            .find(|c: char| !c.is_ascii_alphanumeric())
            .unwrap_or(digits.len());
        let value = i32::from_str_radix(&digits[..end], radix)
            .map_err(|_| format!("bad number {:?}", &digits[..end]))?;
        self.skip(prefix + end);
        Ok(value)
    }

    fn skip(&mut self, len: usize) {
        self.rest = self.rest[len..].trim_start();
    }
}

// ----------------------------------------------------------------- text

fn strip_comment(line: &str) -> &str {
    let mut quote = None;
    for (at, c) in line.char_indices() {
        match (quote, c) {
            (None, ';') => return &line[..at],
            (None, '"' | '\'') => quote = Some(c),
            (Some(open), c) if open == c => quote = None,
            _ => {}
        }
    }
    line
}

fn is_name_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_' || c == '@'
}

fn is_name(text: &str) -> bool {
    text.chars().all(is_name_char) && text.starts_with(|c: char| !c.is_ascii_digit())
}

fn quoted(text: &str) -> Result<&str> {
    text.strip_prefix('"')
        .and_then(|text| text.strip_suffix('"'))
        .filter(|text| text.is_ascii())
        .ok_or_else(|| "expected ASCII text in double quotes".into())
}

/// Number of a note such as `C#4`, counted from A1 = 1.
fn note(token: &str) -> Result<u8> {
    let bad = || format!("bad note {token}");
    let (name, octave) = token.split_at_checked(token.len() - 1).ok_or_else(bad)?;
    let semitone = [
        "C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B",
    ]
    .iter()
    .position(|&n| n == name)
    .ok_or_else(bad)? as i32;
    let octave: i32 = octave.parse().map_err(|_| bad())?;
    let number = octave * 12 + semitone - (12 + 9) + 1;
    if (1..=NOTE_COUNT).contains(&number) {
        Ok(number as u8)
    } else {
        Err(format!("{token} is out of range"))
    }
}

fn byte(value: i32) -> Result<u8> {
    if (-128..256).contains(&value) {
        Ok(value as u8)
    } else {
        Err(format!("{value} does not fit in a byte"))
    }
}

fn word(value: i32) -> Result<u16> {
    u16::try_from(value).map_err(|_| format!("{value} does not fit in a word"))
}

fn word_bytes(value: i32) -> Result<[u8; 2]> {
    word(value).map(u16::to_le_bytes)
}
