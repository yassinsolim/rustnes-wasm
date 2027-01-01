use rustnes_roms::asm::{PRG_LEN, Symbols, assemble};
use rustnes_roms::gfx;

fn code(source: &str) -> Vec<u8> {
    let prg = assemble(&[".code", source], &Symbols::new()).unwrap();
    let end = prg
        .iter()
        .rposition(|&byte| byte != 0xff)
        .map_or(0, |i| i + 1);
    prg[..end].to_vec()
}

fn error(source: &str) -> String {
    assemble(&[source], &Symbols::new())
        .unwrap_err()
        .to_string()
}

#[test]
fn encodes_addressing_modes() {
    for (source, bytes) in [
        ("lda #$42", &[0xa9, 0x42][..]),
        ("lda $42", &[0xa5, 0x42]),
        ("lda $42,x", &[0xb5, 0x42]),
        ("ldx $42,y", &[0xb6, 0x42]),
        ("lda $1234", &[0xad, 0x34, 0x12]),
        ("lda $1234,x", &[0xbd, 0x34, 0x12]),
        ("lda $0042,y", &[0xb9, 0x42, 0x00]),
        ("lda ($42,x)", &[0xa1, 0x42]),
        ("lda ($42),y", &[0xb1, 0x42]),
        ("jmp ($1234)", &[0x6c, 0x34, 0x12]),
        ("asl a", &[0x0a]),
        ("tax", &[0xaa]),
    ] {
        assert_eq!(code(source), bytes, "{source}");
    }
}

#[test]
fn resolves_labels_in_both_directions() {
    let source = "start: jmp end\n@loop: dex\n bne @loop\nend: jmp start";
    assert_eq!(
        code(source),
        [0x4c, 0x06, 0xc0, 0xca, 0xd0, 0xfd, 0x4c, 0x00, 0xc0]
    );
}

#[test]
fn local_labels_restart_at_each_plain_label() {
    let source = "a1: dex\n@l: bne @l\nb1: inx\n@l: bne @l";
    assert_eq!(code(source), [0xca, 0xd0, 0xfe, 0xe8, 0xd0, 0xfe]);
}

#[test]
fn data_directives() {
    assert_eq!(code(".byte 1, $2, %11, 'A'"), [1, 2, 3, 0x41]);
    assert_eq!(code("here: .word here"), [0x00, 0xc0]);
    assert_eq!(code(".text \"HI\""), b"HI");
    // Notes count from A1.
    assert_eq!(code(".notes \"A#1 . A2\""), [2, 0, 13]);
}

#[test]
fn errors_name_their_line() {
    assert!(error(".code\n nop\n bogus").starts_with("line 3:"));
    assert!(error(".code\n lda missing").starts_with("line 2:"));
    assert!(error(".code\n lda #$100").starts_with("line 2:"));
    assert!(error(".code\nx1: nop\nx1: nop").starts_with("line 3:"));
}

#[test]
fn branches_out_of_reach_are_errors() {
    let far = format!(".code\n bne far\n{}far: nop", " nop\n".repeat(128));
    assert!(error(&far).starts_with("line 2:"));
}

#[test]
fn programs_that_do_not_fit_are_errors() {
    let long = format!(".code\n{}", " nop\n".repeat(PRG_LEN));
    assert!(assemble(&[&long], &Symbols::new()).is_err());
}

#[test]
fn tiles_become_bit_planes() {
    let sheet = format!("sprites\ntile DOT\n12300000\n{}", "........\n".repeat(7));
    let sheet = sheet.replace('0', ".");
    let (chr, symbols) = gfx::build(&sheet).unwrap();
    let at = 0x1000 + symbols["DOT"] as usize * 16;
    assert_eq!((chr[at], chr[at + 8]), (0b1010_0000, 0b0110_0000));
    assert_eq!(chr[at + 1], 0);
}

#[test]
fn the_font_sits_at_its_ascii_codes() {
    let (chr, _) = gfx::build("background\n").unwrap();
    let glyph = |c: char| &chr[c as usize * 16..][..16];
    assert!(glyph(' ').iter().all(|&byte| byte == 0));
    assert!(glyph('A').iter().any(|&byte| byte != 0));
    assert_ne!(glyph('A'), glyph('B'));
}
