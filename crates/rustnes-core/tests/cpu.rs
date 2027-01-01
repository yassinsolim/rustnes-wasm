mod common;

use common::{IRQ_COUNT, Machine, NMI_COUNT, Rom};
use rustnes_core::cpu::flag::{B, C, D, I, N, U, V, Z};

const CODE: u16 = 0x8000;
const IDLE_FLAGS: u8 = I | U;

/// Prepares `program` at $8000 with memory set and registers cleared.
fn load(program: &[u8], memory: &[(u16, u8)]) -> Machine {
    let mut machine = Rom::new(0, 2, 0).code(CODE, program).boot();
    for &(addr, value) in memory {
        machine.write(addr, value);
    }
    let cpu = &mut machine.nes.cpu;
    (cpu.a, cpu.x, cpu.y) = (0, 0, 0);
    (cpu.p, cpu.pc) = (IDLE_FLAGS, CODE);
    machine
}

fn steps(machine: &mut Machine, count: usize) -> u32 {
    (0..count).map(|_| machine.nes.step()).sum()
}

/// Runs one instruction with A, X, Y and the carry given.
fn one(program: &[u8], [a, x, y]: [u8; 3], carry: bool, memory: &[(u16, u8)]) -> Machine {
    let mut machine = load(program, memory);
    let cpu = &mut machine.nes.cpu;
    (cpu.a, cpu.x, cpu.y) = (a, x, y);
    cpu.p |= u8::from(carry);
    machine.nes.step();
    machine
}

fn flags(machine: &Machine) -> u8 {
    machine.nes.cpu.p & !IDLE_FLAGS
}

// ------------------------------------------------------------- addressing

/// Loads $42 through the given operand; X is 4 and Y is 6.
fn loads(program: &[u8], memory: &[(u16, u8)]) {
    let machine = one(program, [0, 4, 6], false, memory);
    assert_eq!(machine.nes.cpu.a, 0x42);
}

#[test]
fn immediate() {
    loads(&[0xa9, 0x42], &[]);
}

#[test]
fn zero_page() {
    loads(&[0xa5, 0x80], &[(0x80, 0x42)]);
}

#[test]
fn zero_page_x_wraps_inside_the_page() {
    loads(&[0xb5, 0xfd], &[(0x01, 0x42), (0x101, 0x99)]);
}

#[test]
fn zero_page_y_wraps_inside_the_page() {
    let machine = one(&[0xb6, 0xfd], [0, 0, 6], false, &[(0x03, 0x42)]);
    assert_eq!(machine.nes.cpu.x, 0x42);
}

#[test]
fn absolute() {
    loads(&[0xad, 0x34, 0x02], &[(0x234, 0x42)]);
}

#[test]
fn absolute_x_carries_into_the_next_page() {
    loads(&[0xbd, 0xfe, 0x02], &[(0x302, 0x42)]);
}

#[test]
fn absolute_y_carries_into_the_next_page() {
    loads(&[0xb9, 0xfe, 0x02], &[(0x304, 0x42)]);
}

#[test]
fn indirect_x_reads_its_pointer_inside_page_zero() {
    // $FB + 4 = $FF: the high byte comes from $00, not $0100.
    loads(
        &[0xa1, 0xfb],
        &[(0xff, 0x34), (0x00, 0x02), (0x100, 0x07), (0x234, 0x42)],
    );
}

#[test]
fn indirect_y_adds_to_the_pointer() {
    loads(&[0xb1, 0x80], &[(0x80, 0xfe), (0x81, 0x02), (0x304, 0x42)]);
}

#[test]
fn jmp_absolute() {
    let machine = one(&[0x4c, 0x34, 0x92], [0; 3], false, &[]);
    assert_eq!(machine.nes.cpu.pc, 0x9234);
}

#[test]
fn jmp_indirect() {
    let machine = one(
        &[0x6c, 0x20, 0x02],
        [0; 3],
        false,
        &[(0x220, 0x34), (0x221, 0x92)],
    );
    assert_eq!(machine.nes.cpu.pc, 0x9234);
}

#[test]
fn jmp_indirect_does_not_cross_the_page_of_its_pointer() {
    let memory = [(0x2ff, 0x34), (0x200, 0x92), (0x300, 0xa0)];
    let machine = one(&[0x6c, 0xff, 0x02], [0; 3], false, &memory);
    assert_eq!(machine.nes.cpu.pc, 0x9234);
}

// ------------------------------------------------------- arithmetic, flags

fn adc(a: u8, operand: u8, carry: bool) -> (u8, u8) {
    let machine = one(&[0x69, operand], [a, 0, 0], carry, &[]);
    (machine.nes.cpu.a, flags(&machine))
}

fn sbc(a: u8, operand: u8, carry: bool) -> (u8, u8) {
    let machine = one(&[0xe9, operand], [a, 0, 0], carry, &[]);
    (machine.nes.cpu.a, flags(&machine))
}

#[test]
fn adc_sets_carry_and_overflow_independently() {
    assert_eq!(adc(0x10, 0x20, false), (0x30, 0));
    assert_eq!(adc(0x10, 0x20, true), (0x31, 0));
    assert_eq!(adc(0xff, 0x01, false), (0x00, C | Z));
    assert_eq!(adc(0x7f, 0x01, false), (0x80, N | V));
    assert_eq!(adc(0x80, 0xff, false), (0x7f, C | V));
}

#[test]
fn sbc_borrows_when_carry_is_clear() {
    assert_eq!(sbc(0x30, 0x10, true), (0x20, C));
    assert_eq!(sbc(0x30, 0x10, false), (0x1f, C));
    assert_eq!(sbc(0x10, 0x10, true), (0x00, C | Z));
    assert_eq!(sbc(0x10, 0x20, true), (0xf0, N));
    assert_eq!(sbc(0x80, 0x01, true), (0x7f, C | V));
}

#[test]
fn decimal_mode_is_ignored() {
    let mut machine = load(&[0xf8, 0x69, 0x01], &[]);
    machine.nes.cpu.a = 0x09;
    steps(&mut machine, 2);
    assert_eq!(machine.nes.cpu.a, 0x0a);
    assert_eq!(flags(&machine), D);
}

#[test]
fn compare_works_like_an_unsigned_subtraction() {
    for (opcode, registers) in [(0xc9, [5, 0, 0]), (0xe0, [0, 5, 0]), (0xc0, [0, 0, 5])] {
        for (operand, expected) in [(4, C), (5, C | Z), (6, N)] {
            let machine = one(&[opcode, operand], registers, false, &[]);
            assert_eq!(flags(&machine), expected, "{opcode:02x} {operand}");
        }
    }
}

#[test]
fn logic_operations() {
    for (opcode, result, expected) in [(0x29, 0x80, N), (0x09, 0xf1, N), (0x49, 0x71, 0)] {
        let machine = one(&[opcode, 0xb0], [0xc1, 0, 0], false, &[]);
        assert_eq!(
            (machine.nes.cpu.a, flags(&machine)),
            (result, expected),
            "{opcode:02x}"
        );
    }
}

#[test]
fn bit_copies_the_top_bits_of_memory() {
    let bit = |a, value| flags(&one(&[0x24, 0x80], [a, 0, 0], false, &[(0x80, value)]));
    assert_eq!(bit(0x01, 0xc0), N | V | Z);
    assert_eq!(bit(0x01, 0x41), V);
}

#[test]
fn shifts_pass_bits_through_the_carry() {
    for (opcode, carry, value, result, expected) in [
        (0x0a, true, 0x81, 0x02, C),
        (0x4a, true, 0x81, 0x40, C),
        (0x2a, true, 0x81, 0x03, C),
        (0x2a, false, 0x80, 0x00, C | Z),
        (0x6a, true, 0x80, 0xc0, N),
        (0x6a, false, 0x01, 0x00, C | Z),
    ] {
        let machine = one(&[opcode], [value, 0, 0], carry, &[]);
        assert_eq!(
            (machine.nes.cpu.a, flags(&machine)),
            (result, expected),
            "{opcode:02x} {value:02x}"
        );
    }
}

#[test]
fn shifts_and_counters_change_memory() {
    for (opcode, result) in [
        (0x06, 0x02),
        (0x46, 0x40),
        (0x26, 0x03),
        (0x66, 0xc0),
        (0xe6, 0x82),
        (0xc6, 0x80),
    ] {
        let machine = one(&[opcode, 0x80], [0; 3], true, &[(0x80, 0x81)]);
        assert_eq!(machine.peek(0x80), result, "{opcode:02x}");
    }
}

#[test]
fn registers_count_around_zero() {
    let machine = one(&[0xe8], [0, 0xff, 0], false, &[]);
    assert_eq!((machine.nes.cpu.x, flags(&machine)), (0, Z));
    let machine = one(&[0x88], [0; 3], false, &[]);
    assert_eq!((machine.nes.cpu.y, flags(&machine)), (0xff, N));
}

#[test]
fn transfers_set_flags_except_txs() {
    let machine = one(&[0xaa], [0x80, 0, 0], false, &[]);
    assert_eq!((machine.nes.cpu.x, flags(&machine)), (0x80, N));
    let machine = one(&[0x98], [1, 0, 0], false, &[]);
    assert_eq!((machine.nes.cpu.a, flags(&machine)), (0, Z));
    let machine = one(&[0x9a], [0, 0x80, 0], false, &[]);
    assert_eq!((machine.nes.cpu.sp, flags(&machine)), (0x80, 0));
}

#[test]
fn flag_instructions() {
    for (set, clear, bit) in [(0x38, 0x18, C), (0x78, 0x58, I), (0xf8, 0xd8, D)] {
        let mut machine = load(&[set, clear], &[]);
        machine.nes.step();
        assert_eq!(machine.nes.cpu.p & bit, bit);
        machine.nes.step();
        assert_eq!(machine.nes.cpu.p & bit, 0);
    }
    let mut machine = load(&[0xb8], &[]);
    machine.nes.cpu.p |= V;
    machine.nes.step();
    assert_eq!(flags(&machine), 0);
}

// ------------------------------------------------------------------ stack

#[test]
fn jsr_pushes_the_address_of_its_last_byte_and_rts_returns_behind_it() {
    let mut machine = load(&[0x20, 0x10, 0x80], &[]);
    let sp = machine.nes.cpu.sp;
    machine.nes.step();
    assert_eq!(machine.nes.cpu.pc, 0x8010);
    assert_eq!(machine.peek(0x100 + u16::from(sp)), 0x80);
    assert_eq!(machine.peek(0xff + u16::from(sp)), 0x02);

    let mut machine = Rom::new(0, 2, 0)
        .code(CODE, &[0x20, 0x10, 0x80])
        .code(0x8010, &[0x60])
        .boot();
    machine.nes.cpu.pc = CODE;
    assert_eq!(steps(&mut machine, 2), 12);
    assert_eq!((machine.nes.cpu.pc, machine.nes.cpu.sp), (0x8003, sp));
}

#[test]
fn stack_pointer_wraps_inside_page_one() {
    let mut machine = load(&[0x48, 0x48, 0x68], &[]);
    machine.nes.cpu.sp = 0;
    machine.nes.cpu.a = 0x42;
    machine.nes.step();
    assert_eq!((machine.nes.cpu.sp, machine.peek(0x100)), (0xff, 0x42));
    machine.nes.step();
    assert_eq!((machine.nes.cpu.sp, machine.peek(0x1ff)), (0xfe, 0x42));
}

#[test]
fn php_pushes_the_break_bit_and_plp_ignores_it() {
    let mut machine = load(&[0x08, 0xa9, 0xff, 0x48, 0x28], &[]);
    let sp = u16::from(machine.nes.cpu.sp);
    machine.nes.step();
    assert_eq!(machine.peek(0x100 + sp), U | B | I);
    steps(&mut machine, 3);
    assert_eq!(machine.nes.cpu.p, !B);
}

// ------------------------------------------------------------- interrupts

#[test]
fn brk_skips_a_byte_and_pushes_the_break_bit() {
    let mut machine = load(&[0x00], &[]);
    let sp = u16::from(machine.nes.cpu.sp);
    assert_eq!(machine.nes.step(), 7);
    assert_eq!(machine.nes.cpu.pc, 0xff60);
    assert_eq!(machine.peek(0x100 + sp), 0x80);
    assert_eq!(machine.peek(0xff + sp), 0x02);
    assert_eq!(machine.peek(0xfe + sp) & B, B);
}

#[test]
fn nmi_comes_once_per_frame_and_returns() {
    let mut machine = Rom::new(0, 2, 0).boot();
    machine.write(0x2000, 0x80);
    machine.run_until(|nes| nes.bus.ppu.scanline() == 100);
    let before = machine.peek(NMI_COUNT);
    let sp = machine.nes.cpu.sp;
    machine.frames(5);
    machine.run_until(|nes| nes.bus.ppu.scanline() == 100);
    assert_eq!(machine.peek(NMI_COUNT), before + 5);
    assert_eq!(machine.nes.cpu.sp, sp);
}

#[test]
fn nmi_pushes_no_break_bit_and_takes_seven_cycles() {
    let mut machine = Rom::new(0, 2, 0).boot();
    machine.write(0x2000, 0x80);
    machine.run_until(|nes| nes.cpu.pc != 0xff50);
    let sp = u16::from(machine.nes.cpu.sp);
    let mut last = 0;
    while machine.nes.cpu.pc != 0xff50 {
        last = machine.nes.step();
    }
    assert_eq!(last, 7);
    assert_eq!(machine.peek(0xfe + sp) & (B | U), U);
}

#[test]
fn irq_waits_for_the_interrupt_flag() {
    let mut machine = Rom::new(0, 2, 0).boot();
    machine.write(0x4017, 0);
    machine.frames(3);
    assert_eq!(machine.peek(IRQ_COUNT), 0);
    machine.allow_irq();
    machine.frames(3);
    assert!((3..=4).contains(&machine.peek(IRQ_COUNT)));
}

#[test]
fn cli_delays_a_pending_irq_by_one_instruction() {
    let mut machine = load(&[0x58, 0xe8, 0xe8], &[(0x4017, 0)]);
    machine.nes.cpu.pc = 0xff40;
    machine.frames(2);
    machine.nes.cpu.pc = CODE;
    machine.nes.cpu.x = 0;
    steps(&mut machine, 3);
    assert_eq!((machine.nes.cpu.x, machine.nes.cpu.pc), (1, 0xff60));
}

#[test]
fn reset_keeps_registers_and_memory() {
    let mut machine = load(&[], &[(0x300, 0x42)]);
    machine.nes.cpu.a = 0x12;
    machine.nes.cpu.p &= !I;
    let sp = machine.nes.cpu.sp;
    machine.nes.reset();
    let cpu = &machine.nes.cpu;
    assert_eq!((cpu.a, cpu.sp, cpu.pc), (0x12, sp - 3, 0xff40));
    assert_eq!(cpu.p & I, I);
    assert_eq!(machine.peek(0x300), 0x42);
}

// ----------------------------------------------------------------- timing

/// Cycles of every opcode without penalties; 0 marks those that jam.
#[rustfmt::skip]
const CYCLES: [u8; 256] = [
    7,6,0,8,3,3,5,5,3,2,2,2,4,4,6,6, 2,5,0,8,4,4,6,6,2,4,2,7,4,4,7,7,
    6,6,0,8,3,3,5,5,4,2,2,2,4,4,6,6, 2,5,0,8,4,4,6,6,2,4,2,7,4,4,7,7,
    6,6,0,8,3,3,5,5,3,2,2,2,3,4,6,6, 2,5,0,8,4,4,6,6,2,4,2,7,4,4,7,7,
    6,6,0,8,3,3,5,5,4,2,2,2,5,4,6,6, 2,5,0,8,4,4,6,6,2,4,2,7,4,4,7,7,
    2,6,2,6,3,3,3,3,2,2,2,2,4,4,4,4, 2,6,0,6,4,4,4,4,2,5,2,5,5,5,5,5,
    2,6,2,6,3,3,3,3,2,2,2,2,4,4,4,4, 2,5,0,5,4,4,4,4,2,4,2,4,4,4,4,4,
    2,6,2,8,3,3,5,5,2,2,2,2,4,4,6,6, 2,5,0,8,4,4,6,6,2,4,2,7,4,4,7,7,
    2,6,2,8,3,3,5,5,2,2,2,2,4,4,6,6, 2,5,0,8,4,4,6,6,2,4,2,7,4,4,7,7,
];

#[test]
fn every_opcode_takes_its_documented_time() {
    let mut code = vec![0xea; 256 * 4];
    for opcode in 0..=255u8 {
        code[usize::from(opcode) * 4..][..3].copy_from_slice(&[opcode, 0x20, 0x02]);
    }
    // Without frame interrupts, which RTI would let through.
    let mut machine = load(&code, &[(0x4017, 0x40)]);
    for opcode in 0..=255u8 {
        let expected = u32::from(CYCLES[usize::from(opcode)]);
        if expected == 0 {
            continue;
        }
        let cpu = &mut machine.nes.cpu;
        (cpu.a, cpu.x, cpu.y, cpu.sp) = (0, 1, 1, 0xf0);
        // BVC, BCC, BNE and BPL branch, their opposites do not.
        cpu.p = IDLE_FLAGS;
        cpu.pc = CODE + u16::from(opcode) * 4;
        let branch_taken = opcode & 0x3f == 0x10 || opcode == 0xd0;
        let taken = if opcode & 0x1f == 0x10 {
            u32::from(branch_taken)
        } else {
            0
        };
        // Zero page pointers at $20 are 0, which makes writes go to $0001.
        assert_eq!(machine.nes.step(), expected + taken, "opcode {opcode:02x}");
    }
}

#[test]
fn reads_take_longer_across_a_page_but_writes_do_not() {
    let pointer = [(0x80, 0xff), (0x81, 0x02)];
    for (program, cycles) in [
        (&[0xbd, 0xff, 0x02][..], 5),
        (&[0xb9, 0xff, 0x02], 5),
        (&[0xb1, 0x80], 6),
        (&[0x9d, 0xff, 0x02], 5),
        (&[0x91, 0x80], 6),
        (&[0xfe, 0xff, 0x02], 7),
    ] {
        let mut machine = load(program, &pointer);
        (machine.nes.cpu.x, machine.nes.cpu.y) = (1, 1);
        assert_eq!(machine.nes.step(), cycles, "{program:02x?}");
    }
}

#[test]
fn branches_cost_one_cycle_when_taken_and_two_across_a_page() {
    let mut machine = load(&[0xb0, 0x10, 0x90, 0x10], &[]);
    assert_eq!(machine.nes.step(), 2);
    assert_eq!(machine.nes.step(), 3);
    assert_eq!(machine.nes.cpu.pc, 0x8014);
    let mut machine = load(&[0x90, 0x80], &[]);
    assert_eq!(machine.nes.step(), 4);
    assert_eq!(machine.nes.cpu.pc, 0x7f82);
}

#[test]
fn sprite_dma_copies_a_page_and_halts_for_513_or_514_cycles() {
    // LDA #2; STA $4014; NOP, with and without an extra odd cycle before.
    let mut times = [&[0xa9, 2][..], &[0xa5, 0x02]].map(|load_page| {
        let program = [load_page, &[0x8d, 0x14, 0x40, 0xea]].concat();
        let mut memory: Vec<(u16, u8)> = (0..=255).map(|i| (0x200 + i, !(i as u8))).collect();
        memory.extend([(0x2003, 0), (0x02, 2)]);
        let mut machine = load(&program, &memory);
        machine.nes.step();
        let total = steps(&mut machine, 2);
        for (i, &byte) in machine.nes.bus.ppu.oam().iter().enumerate() {
            let implemented = if i % 4 == 2 { 0xe3 } else { 0xff };
            assert_eq!(byte, !(i as u8) & implemented);
        }
        total - 4 - 2
    });
    times.sort();
    assert_eq!(times, [513, 514]);
}

// -------------------------------------------------------------------- bus

#[test]
fn work_ram_repeats_every_2_kib() {
    let mut machine = Rom::new(0, 2, 0).boot();
    machine.write(0x1923, 0x42);
    assert_eq!(machine.read(0x0123), 0x42);
    assert_eq!(machine.read(0x0923), 0x42);
}

#[test]
fn controllers_shift_out_buttons_from_a_to_right() {
    let mut machine = Rom::new(0, 2, 0).boot();
    machine.nes.set_buttons(0, 0b1010_0101);
    machine.nes.set_buttons(1, 0b0000_0010);
    machine.write(0x4016, 1);
    assert_eq!(machine.read(0x4016) & 1, 1);
    assert_eq!(machine.read(0x4016) & 1, 1, "the strobe keeps reloading");
    machine.write(0x4016, 0);
    let mut buttons = |port| -> Vec<u8> { (0..10).map(|_| machine.read(port) & 1).collect() };
    assert_eq!(buttons(0x4016), [1, 0, 1, 0, 0, 1, 0, 1, 1, 1]);
    assert_eq!(buttons(0x4017), [0, 1, 0, 0, 0, 0, 0, 0, 1, 1]);
}
