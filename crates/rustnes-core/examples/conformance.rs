//! Runs test ROMs that report through $6000 and prints their verdicts:
//! `cargo run --release -p rustnes-core --example conformance -- FILES...`
//!
//! With `--screen`, prints the nametable text of ROMs that only draw it.

use rustnes_core::Nes;

const MAX_FRAMES: u32 = 60 * 60;
const SCREEN_FRAMES: u32 = 60 * 40;

fn screen_text(nes: &Nes) -> String {
    let mut text = String::new();
    for row in 0..30 {
        let line: String = (0..32)
            .map(|x| nes.bus.ppu.peek(0x2000 + row * 32 + x, &nes.bus.cart))
            .map(|tile| {
                if (0x20..0x7f).contains(&tile) {
                    tile.into()
                } else {
                    ' '
                }
            })
            .collect();
        if !line.trim().is_empty() {
            text += line.trim();
            text += " / ";
        }
    }
    text
}

fn run(nes: &mut Nes) -> String {
    let mut reset_at = None;
    for frame in 0..MAX_FRAMES {
        nes.run_frame();
        let signature = [0x6001, 0x6002, 0x6003].map(|addr| nes.bus.peek(addr));
        if signature != [0xde, 0xb0, 0x61] {
            continue;
        }
        match nes.bus.peek(0x6000) {
            0x80 => reset_at = None,
            0x81 => {
                // The ROM asks for a reset after at least 100 ms.
                if *reset_at.get_or_insert(frame + 10) == frame {
                    nes.reset();
                    reset_at = None;
                }
            }
            code => {
                let text: Vec<u8> = (0x6004..0x7000)
                    .map(|addr| nes.bus.peek(addr))
                    .take_while(|&byte| byte != 0)
                    .collect();
                let text = String::from_utf8_lossy(&text);
                let verdict = if code == 0 { "pass" } else { "FAIL" };
                return format!("{verdict} {code}: {}", text.trim().replace('\n', " / "));
            }
        }
    }
    format!("no verdict: {}", screen_text(nes))
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut screen = false;
    for path in std::env::args().skip(1) {
        if path == "--screen" {
            screen = true;
            continue;
        }
        let verdict = match Nes::new(&std::fs::read(&path)?) {
            Err(error) => error.to_string(),
            Ok(mut nes) if screen => {
                for _ in 0..SCREEN_FRAMES {
                    nes.run_frame();
                }
                screen_text(&nes)
            }
            Ok(mut nes) => run(&mut nes),
        };
        println!("{path}: {verdict}");
    }
    Ok(())
}
