//! Builds the 8 KiB of tile graphics from text.
//!
//! ```text
//! background            ; or sprites: picks the pattern table
//! big HELO              ; double-size letters for titles (BIG_H, ...)
//! tile STAR             ; 8 rows of 8 dots: . is transparent, 1 to 3 colours
//! meta SHIP             ; 16 rows of 16 dots, stored as four tiles
//! mirror SHIP           ; the same from the left half only
//! ```
//!
//! Each name becomes a symbol with the number of its first tile. Background
//! tiles $20 to $5F hold the font, so text is plain ASCII.

use crate::asm::{AsmError, Symbols};

pub const CHR_LEN: usize = 0x2000;
const TABLE_TILES: usize = 256;
const FONT: std::ops::Range<usize> = 0x20..0x60;

/// Seven rows per glyph, leftmost dot in bit 7.
#[rustfmt::skip]
const GLYPHS: &[(u8, [u8; 7])] = &[
    (b'A', [0x7e, 0xc6, 0xc6, 0xc6, 0xfe, 0xc6, 0xc6]),
    (b'B', [0xfc, 0xc6, 0xc6, 0xfc, 0xc6, 0xc6, 0xfc]),
    (b'C', [0x7e, 0xc0, 0xc0, 0xc0, 0xc0, 0xc0, 0x7e]),
    (b'D', [0xfc, 0xc6, 0xc6, 0xc6, 0xc6, 0xc6, 0xfc]),
    (b'E', [0xfe, 0xc0, 0xc0, 0xf8, 0xc0, 0xc0, 0xfe]),
    (b'F', [0xfe, 0xc0, 0xc0, 0xf8, 0xc0, 0xc0, 0xc0]),
    (b'G', [0x7e, 0xc0, 0xc0, 0xce, 0xc6, 0xc6, 0x7e]),
    (b'H', [0xc6, 0xc6, 0xc6, 0xfe, 0xc6, 0xc6, 0xc6]),
    (b'I', [0x3c, 0x18, 0x18, 0x18, 0x18, 0x18, 0x3c]),
    (b'J', [0x06, 0x06, 0x06, 0x06, 0xc6, 0xc6, 0x7c]),
    (b'K', [0xc6, 0xc6, 0xcc, 0xf8, 0xcc, 0xc6, 0xc6]),
    (b'L', [0xc0, 0xc0, 0xc0, 0xc0, 0xc0, 0xc0, 0xfe]),
    (b'M', [0xee, 0xfe, 0xd6, 0xd6, 0xc6, 0xc6, 0xc6]),
    (b'N', [0xc6, 0xe6, 0xf6, 0xd6, 0xde, 0xce, 0xc6]),
    (b'O', [0xfe, 0xc6, 0xc6, 0xc6, 0xc6, 0xc6, 0xfe]),
    (b'P', [0xfe, 0xc6, 0xc6, 0xc6, 0xfe, 0xc0, 0xc0]),
    (b'Q', [0xfe, 0xc6, 0xc6, 0xc6, 0xd6, 0xce, 0xfe]),
    (b'R', [0xfe, 0xc6, 0xc6, 0xfc, 0xcc, 0xc6, 0xc6]),
    (b'S', [0x7e, 0xc0, 0xc0, 0x7c, 0x06, 0x06, 0xfc]),
    (b'T', [0x7e, 0x18, 0x18, 0x18, 0x18, 0x18, 0x18]),
    (b'U', [0xc6, 0xc6, 0xc6, 0xc6, 0xc6, 0xc6, 0x7c]),
    (b'V', [0xc6, 0xc6, 0xc6, 0xc6, 0x6c, 0x38, 0x10]),
    (b'W', [0xc6, 0xc6, 0xc6, 0xd6, 0xd6, 0xfe, 0x6c]),
    (b'X', [0xc6, 0xc6, 0x6c, 0x38, 0x6c, 0xc6, 0xc6]),
    (b'Y', [0xc6, 0xc6, 0xc6, 0x7e, 0x06, 0x06, 0xfc]),
    (b'Z', [0xfe, 0x06, 0x0c, 0x38, 0x60, 0xc0, 0xfe]),
    (b'0', [0xfe, 0xc6, 0xce, 0xd6, 0xe6, 0xc6, 0xfe]),
    (b'1', [0x18, 0x38, 0x18, 0x18, 0x18, 0x18, 0x3c]),
    (b'2', [0xfc, 0x06, 0x06, 0x7e, 0xc0, 0xc0, 0xfe]),
    (b'3', [0xfc, 0x06, 0x06, 0x3c, 0x06, 0x06, 0xfc]),
    (b'4', [0xc6, 0xc6, 0xc6, 0xfe, 0x06, 0x06, 0x06]),
    (b'5', [0xfe, 0xc0, 0xc0, 0xfc, 0x06, 0x06, 0xfc]),
    (b'6', [0x7e, 0xc0, 0xc0, 0xfe, 0xc6, 0xc6, 0xfe]),
    (b'7', [0xfe, 0x06, 0x0c, 0x18, 0x30, 0x30, 0x30]),
    (b'8', [0xfe, 0xc6, 0xc6, 0x7c, 0xc6, 0xc6, 0xfe]),
    (b'9', [0xfe, 0xc6, 0xc6, 0xfe, 0x06, 0x06, 0xfc]),
    (b'!', [0x18, 0x18, 0x18, 0x18, 0x18, 0x00, 0x18]),
    (b'?', [0xfc, 0x06, 0x06, 0x3c, 0x30, 0x00, 0x30]),
    (b'.', [0x00, 0x00, 0x00, 0x00, 0x00, 0x18, 0x18]),
    (b',', [0x00, 0x00, 0x00, 0x00, 0x18, 0x18, 0x30]),
    (b'-', [0x00, 0x00, 0x00, 0x7e, 0x00, 0x00, 0x00]),
    (b'+', [0x00, 0x18, 0x18, 0x7e, 0x18, 0x18, 0x00]),
    (b'=', [0x00, 0x00, 0x7e, 0x00, 0x7e, 0x00, 0x00]),
    (b':', [0x00, 0x18, 0x18, 0x00, 0x18, 0x18, 0x00]),
    (b'/', [0x06, 0x0c, 0x0c, 0x18, 0x30, 0x30, 0x60]),
    (b'<', [0x0c, 0x18, 0x30, 0x60, 0x30, 0x18, 0x0c]),
    (b'>', [0x60, 0x30, 0x18, 0x0c, 0x18, 0x30, 0x60]),
    (b'#', [0x6c, 0xfe, 0x6c, 0x6c, 0xfe, 0x6c, 0x00]),
    (b'*', [0x00, 0x6c, 0x38, 0xfe, 0x38, 0x6c, 0x00]),
];

fn glyph(letter: u8) -> Option<&'static [u8; 7]> {
    GLYPHS
        .iter()
        .find(|(code, _)| *code == letter)
        .map(|(_, rows)| rows)
}

/// A picture of 2-bit colours, a multiple of eight dots wide and high.
struct Art {
    width: usize,
    dots: Vec<u8>,
}

impl Art {
    fn new(size: usize, color: impl Fn(usize, usize) -> u8) -> Self {
        Self {
            width: size,
            dots: (0..size * size)
                .map(|i| color(i % size, i / size))
                .collect(),
        }
    }

    /// The tiles row by row, each with its low bit plane first.
    fn encode(&self) -> Vec<u8> {
        let tiles = self.width / 8;
        let mut out = Vec::new();
        for tile in 0..tiles * tiles {
            let origin = tile / tiles * 8 * self.width + tile % tiles * 8;
            for plane in 0..2 {
                out.extend((0..8).map(|row| {
                    self.dots[origin + row * self.width..][..8]
                        .iter()
                        .fold(0, |bits, dot| bits << 1 | dot >> plane & 1)
                }));
            }
        }
        out
    }
}

/// Compiles a tile sheet to both pattern tables and the symbols in it.
pub fn build(sheet: &str) -> Result<(Vec<u8>, Symbols), AsmError> {
    let mut chr = vec![0; CHR_LEN];
    for (letter, rows) in GLYPHS {
        let art = Art::new(8, |x, y| match rows.get(y) {
            Some(row) if row << x & 0x80 != 0 => 1 + u8::from(y > 3),
            _ => 0,
        });
        chr[usize::from(*letter) * 16..][..16].copy_from_slice(&art.encode());
    }

    let mut symbols = Symbols::new();
    // Tile 0 stays blank in both tables.
    let mut next = [1, 1];
    let mut table = 0;
    let mut lines = sheet.lines().enumerate();
    while let Some((index, line)) = lines.next() {
        let error = |message: String| AsmError {
            line: index + 1,
            message,
        };
        let line = line.split(';').next().unwrap_or_default();
        let mut words = line.split_whitespace();
        let Some(kind) = words.next() else { continue };
        let name = words.next().unwrap_or_default();
        let mut add = |name: &str, art: &Art| {
            let data = art.encode();
            let count = data.len() / 16;
            let first = &mut next[table];
            if table == 0 && *first < FONT.end && *first + count > FONT.start {
                *first = FONT.end;
            }
            if *first + count > TABLE_TILES {
                return Err(error("pattern table is full".into()));
            }
            let at = (table * TABLE_TILES + *first) * 16;
            chr[at..at + data.len()].copy_from_slice(&data);
            if symbols.insert(name.to_owned(), *first as i32).is_some() {
                return Err(error(format!("{name} is defined twice")));
            }
            *first += count;
            Ok(())
        };
        match kind {
            "background" => table = 0,
            "sprites" => table = 1,
            "big" => {
                for letter in name.bytes() {
                    let letter_name = letter as char;
                    let rows = glyph(letter)
                        .ok_or_else(|| error(format!("no glyph for {letter_name}")))?;
                    add(&format!("BIG_{letter_name}"), &big_letter(rows))?;
                }
            }
            "tile" | "meta" | "mirror" => {
                let size = if kind == "tile" { 8 } else { 16 };
                let width = if kind == "mirror" { 8 } else { size };
                let mut dots = Vec::with_capacity(size * size);
                for row in 0..size {
                    let text = lines.next().map_or("", |(_, text)| text.trim());
                    let colors = text
                        .bytes()
                        .map(|c| match c {
                            b'.' => Some(0),
                            b'1'..=b'3' => Some(c - b'0'),
                            _ => None,
                        })
                        .collect::<Option<Vec<u8>>>()
                        .filter(|colors| colors.len() == width)
                        .ok_or_else(|| {
                            error(format!("row {} of {name} must have {width} dots", row + 1))
                        })?;
                    dots.extend(&colors);
                    if kind == "mirror" {
                        dots.extend(colors.iter().rev());
                    }
                }
                add(name, &Art { width: size, dots })?;
            }
            _ => return Err(error(format!("unknown entry {kind}"))),
        }
    }
    Ok((chr, symbols))
}

/// A glyph at twice the size in two colours, with a shadow in the third.
fn big_letter(rows: &[u8; 7]) -> Art {
    let filled = |x: Option<usize>, y: Option<usize>| match (x, y) {
        (Some(x), Some(y)) if x < 16 && y < 14 => rows[y / 2] << (x / 2) & 0x80 != 0,
        _ => false,
    };
    Art::new(16, |x, y| {
        if filled(Some(x), Some(y)) {
            1 + u8::from(y > 6)
        } else if filled(x.checked_sub(1), y.checked_sub(1)) {
            3
        } else {
            0
        }
    })
}
