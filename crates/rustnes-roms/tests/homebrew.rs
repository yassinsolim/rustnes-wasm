//! Plays the three cartridges.

use rustnes_core::{Cartridge, Nes, Rewind, button, debug::sprites};
use rustnes_roms::HOMEBREW;
use std::collections::HashSet;

const VANGUARD: usize = 0;
const DODGER: usize = 1;
const STUDIO: usize = 2;

fn hold(nes: &mut Nes, buttons: u8, frames: usize) {
    nes.set_buttons(0, buttons);
    for _ in 0..frames {
        nes.run_frame();
        nes.bus.apu.clear_samples();
    }
}

fn boot(game: usize) -> Nes {
    Nes::new(&HOMEBREW[game].build().unwrap()).unwrap()
}

/// Passes the title screen.
fn start(game: usize) -> Nes {
    let mut nes = boot(game);
    hold(&mut nes, 0, 60);
    hold(&mut nes, button::START, 5);
    hold(&mut nes, 0, 40);
    nes
}

fn picture(nes: &Nes) -> Vec<u8> {
    let mut out = vec![0; 256 * 240 * 4];
    nes.render(&mut out);
    out
}

/// Text in the nametables: the font sits at the ASCII codes.
fn text(nes: &Nes) -> String {
    (0x2000..0x3000)
        .map(|addr| nes.bus.ppu.peek(addr, &nes.bus.cart))
        .map(|tile| match tile {
            0x20..0x60 => char::from(tile),
            _ => ' ',
        })
        .collect()
}

/// The two digits behind a label.
fn number(nes: &Nes, label: &str) -> u32 {
    let text = text(nes);
    let at = text.find(label).unwrap() + label.len();
    text[at..at + 3].trim().parse().unwrap()
}

/// Top left corner of the sprite in an OAM slot.
fn position(nes: &Nes, slot: usize) -> (i32, i32) {
    let sprite = sprites(nes)[slot];
    (sprite.x.into(), sprite.y.into())
}

/// Like [`position`], waiting while the sprite is hidden below the screen.
fn blinking_position(nes: &mut Nes, slot: usize) -> (i32, i32) {
    hold(nes, 0, 1);
    while position(nes, slot).1 >= 240 {
        hold(nes, 0, 1);
    }
    position(nes, slot)
}

#[test]
fn files_are_ines_1_with_mapper_0() {
    for game in &HOMEBREW {
        let file = game.build().unwrap();
        assert_eq!(file.len(), 16 + 0x4000 + 0x2000, "{}", game.name);
        assert_eq!(file[7..16], [0; 9]);
        assert_eq!(Cartridge::parse(&file).unwrap().mapper_id(), 0);
    }
}

#[test]
fn committed_files_match_their_source() {
    for game in &HOMEBREW {
        let path = format!("{}/../../roms/{}.nes", env!("CARGO_MANIFEST_DIR"), game.id);
        assert!(
            std::fs::read(path).unwrap() == game.build().unwrap(),
            "{}",
            game.id
        );
    }
}

#[test]
fn every_game_animates_a_colourful_picture() {
    for (index, game) in HOMEBREW.iter().enumerate() {
        let mut nes = start(index);
        let mut pictures = HashSet::new();
        for _ in 0..180 {
            nes.run_frame();
            pictures.insert(picture(&nes));
        }
        assert!(pictures.len() > 90, "{}: {}", game.name, pictures.len());
        let last = picture(&nes);
        let colors: HashSet<_> = last.as_chunks::<4>().0.iter().collect();
        assert!(colors.len() >= 6, "{}: {} colours", game.name, colors.len());
    }
}

#[test]
fn every_game_answers_every_direction() {
    for (index, game) in HOMEBREW.iter().enumerate() {
        for direction in [button::UP, button::DOWN, button::LEFT, button::RIGHT] {
            let (mut idle, mut moved) = (start(index), start(index));
            // Players blink at first, so a single frame may not show them.
            let differs = (0..30).any(|_| {
                hold(&mut idle, 0, 1);
                hold(&mut moved, direction, 1);
                picture(&idle) != picture(&moved)
            });
            assert!(differs, "{} {direction:02x}", game.name);
        }
    }
}

#[test]
fn every_game_makes_sound() {
    for (index, game) in HOMEBREW.iter().enumerate() {
        let mut nes = start(index);
        nes.set_buttons(0, button::A);
        for _ in 0..12 {
            nes.run_frame();
        }
        let samples = nes.bus.apu.samples();
        let loudest = samples.iter().fold(0f32, |max, s| max.max(s.abs()));
        assert!(loudest > 0.05, "{}: {loudest}", game.name);
    }
}

#[test]
fn games_never_jam_under_random_input() {
    for (index, game) in HOMEBREW.iter().enumerate() {
        let mut nes = boot(index);
        let mut random = 0x2a03_u32;
        for _ in 0..600 {
            random = random.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            hold(&mut nes, (random >> 16) as u8, 4);
        }
        assert!(!nes.cpu.jammed, "{}", game.name);
        assert!(nes.cpu.pc >= 0xc000, "{}", game.name);
        assert!(nes.cpu.sp > 0x80, "{}: stack leak", game.name);
    }
}

#[test]
fn ten_seconds_of_rewind_stay_small() {
    for (index, game) in HOMEBREW.iter().enumerate() {
        let mut nes = start(index);
        let mut rewind = Rewind::default();
        for _ in 0..620 {
            hold(&mut nes, button::A | button::RIGHT, 1);
            rewind.record(&mut nes);
        }
        let megabytes = rewind.size() as f32 / 1e6;
        assert!(megabytes < 30.0, "{}: {megabytes} MB", game.name);
    }
}

#[test]
fn vanguard_ship_flies_within_the_screen() {
    let mut nes = start(VANGUARD);
    let (x, y) = position(&nes, 1);
    hold(&mut nes, button::RIGHT | button::UP, 15);
    let (x2, y2) = position(&nes, 1);
    assert!(x2 > x && y2 < y, "{x},{y} then {x2},{y2}");
    hold(&mut nes, button::RIGHT, 200);
    let edge = position(&nes, 1).0;
    hold(&mut nes, button::RIGHT, 10);
    assert!(edge > 200 && position(&nes, 1).0 == edge);
}

#[test]
fn vanguard_scores_hits() {
    let mut nes = start(VANGUARD);
    assert_eq!(number(&nes, "SCORE "), 0);
    // Sweep across the screen under constant fire.
    for _ in 0..8 {
        hold(&mut nes, button::A | button::LEFT, 60);
        hold(&mut nes, button::A | button::RIGHT, 60);
    }
    let best = number(&nes, "SCORE ").max(number(&nes, "BEST "));
    assert!(best > 0);
}

#[test]
fn vanguard_pauses() {
    let mut nes = start(VANGUARD);
    hold(&mut nes, button::START, 5);
    hold(&mut nes, 0, 5);
    let (ship, before) = (position(&nes, 1), sprites(&nes));
    hold(&mut nes, button::RIGHT, 30);
    assert_eq!(position(&nes, 1), ship);
    assert!(sprites(&nes) == before);
}

#[test]
fn dodger_moves_in_eight_directions() {
    use button::{DOWN, LEFT, RIGHT, UP};
    for (buttons, dx, dy) in [
        (RIGHT, 1, 0),
        (RIGHT | DOWN, 1, 1),
        (DOWN, 0, 1),
        (LEFT | DOWN, -1, 1),
        (LEFT, -1, 0),
        (LEFT | UP, -1, -1),
        (UP, 0, -1),
        (RIGHT | UP, 1, -1),
    ] {
        let mut nes = start(DODGER);
        let (x, y) = blinking_position(&mut nes, 0);
        hold(&mut nes, buttons, 12);
        let (x2, y2) = blinking_position(&mut nes, 0);
        assert_eq!(((x2 - x).signum(), (y2 - y).signum()), (dx, dy));
    }
}

#[test]
fn studio_plays_notes_on_the_pulse_and_triangle_channels() {
    let mut nes = start(STUDIO);
    assert_eq!(nes.bus.apu.levels()[..3], [0, 0, 0]);
    hold(&mut nes, button::A, 6);
    assert!(nes.bus.apu.levels()[0] > 0);
    hold(&mut nes, button::A | button::B, 6);
    assert_eq!(nes.bus.apu.levels()[2], 15);
}
