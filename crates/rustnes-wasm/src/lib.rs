//! WebAssembly interface: one console, plain C exports, no JS glue.
//!
//! Bulk data crosses through buffers owned by this module. The host writes
//! requests into the input buffer and reads results from the output or pixel
//! buffers. Pointers are only valid until the next call, because any call may
//! reallocate or grow memory.

use rustnes_core::debug::{
    NAMETABLES_HEIGHT, NAMETABLES_WIDTH, PATTERNS_HEIGHT, PATTERNS_WIDTH, render_nametables,
    render_patterns, sprites,
};
use rustnes_core::palette::rgba;
use rustnes_core::ppu::{HEIGHT, WIDTH};
use rustnes_core::{Nes, Rewind};
use rustnes_roms::HOMEBREW;
use std::cell::RefCell;

/// Lines in the debugger's disassembly view.
const LISTING: usize = 14;

struct Host {
    console: Option<Nes>,
    rewind: Rewind,
    input: Vec<u8>,
    output: Vec<u8>,
    screen: Vec<u8>,
    patterns: Vec<u8>,
    nametables: Vec<u8>,
}

thread_local! {
    static HOST: RefCell<Host> = RefCell::new(Host {
        console: None,
        rewind: Rewind::default(),
        input: Vec::new(),
        output: Vec::new(),
        screen: vec![0; WIDTH * HEIGHT * 4],
        patterns: vec![0; PATTERNS_WIDTH * PATTERNS_HEIGHT * 4],
        nametables: vec![0; NAMETABLES_WIDTH * NAMETABLES_HEIGHT * 4],
    });
}

fn host<T>(action: impl FnOnce(&mut Host) -> T) -> T {
    HOST.with_borrow_mut(action)
}

/// Runs `action` on the console, or returns the default without a cartridge.
fn console<T: Default>(action: impl FnOnce(&mut Nes) -> T) -> T {
    host(|host| host.console.as_mut().map(action).unwrap_or_default())
}

impl Host {
    fn respond(&mut self, data: impl Into<Vec<u8>>) -> usize {
        self.output = data.into();
        self.output.len()
    }
}

/// Sizes the input buffer for `len` bytes and returns where to write them.
#[unsafe(no_mangle)]
pub extern "C" fn input_buffer(len: usize) -> *mut u8 {
    host(|host| {
        host.input.clear();
        host.input.resize(len, 0);
        host.input.as_mut_ptr()
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn output_ptr() -> *const u8 {
    host(|host| host.output.as_ptr())
}

/// Assembles a bundled cartridge into the output buffer and returns its
/// length, or 0 when there is no such cartridge.
#[unsafe(no_mangle)]
pub extern "C" fn homebrew_rom(index: usize) -> usize {
    host(|host| {
        let rom = HOMEBREW.get(index).and_then(|game| game.build().ok());
        host.respond(rom.unwrap_or_default())
    })
}

/// Inserts the ROM in the input buffer. Returns 0 on success; otherwise the
/// length of an error message in the output buffer, with the previous
/// cartridge still running.
#[unsafe(no_mangle)]
pub extern "C" fn load_rom() -> usize {
    host(|host| match Nes::new(&std::mem::take(&mut host.input)) {
        Ok(mut console) => {
            host.rewind.clear();
            host.rewind.record(&mut console);
            host.console = Some(console);
            0
        }
        Err(error) => host.respond(error.to_string()),
    })
}

/// Describes the cartridge as JSON.
#[unsafe(no_mangle)]
pub extern "C" fn cartridge_info() -> usize {
    host(|host| {
        let json = host.console.as_ref().map(|nes| {
            let cart = &nes.bus.cart;
            format!(
                r#"{{"mapper":{},"board":"{}","prgSize":{},"chrSize":{},"battery":{},"id":"{:08x}"}}"#,
                cart.mapper_id(),
                cart.mapper_name(),
                cart.prg_size(),
                cart.chr_rom_size(),
                cart.has_battery(),
                cart.fingerprint(),
            )
        });
        host.respond(json.unwrap_or_default())
    })
}

/// Runs to the next complete picture and remembers it for rewinding; returns
/// CPU cycles.
#[unsafe(no_mangle)]
pub extern "C" fn run_frame() -> u32 {
    host(|host| {
        let Some(nes) = &mut host.console else {
            return 0;
        };
        let cycles = nes.run_frame();
        host.rewind.record(nes);
        cycles
    })
}

/// Goes back one frame; returns false at the start of the recording.
#[unsafe(no_mangle)]
pub extern "C" fn rewind_frame() -> bool {
    host(|host| match &mut host.console {
        Some(nes) => host.rewind.step_back(nes),
        None => false,
    })
}

/// Number of frames that can be rewound.
#[unsafe(no_mangle)]
pub extern "C" fn rewind_len() -> usize {
    host(|host| host.rewind.len())
}

/// Runs one instruction; returns CPU cycles.
#[unsafe(no_mangle)]
pub extern "C" fn step() -> u32 {
    console(Nes::step)
}

#[unsafe(no_mangle)]
pub extern "C" fn reset() {
    console(Nes::reset);
}

/// Bits 0-7: A, B, Select, Start, Up, Down, Left, Right.
#[unsafe(no_mangle)]
pub extern "C" fn set_buttons(mask: u8) {
    console(|nes| nes.set_buttons(0, mask));
}

/// Draws the last picture as 256×240 RGBA.
#[unsafe(no_mangle)]
pub extern "C" fn render_screen() -> *const u8 {
    host(|host| {
        if let Some(nes) = &host.console {
            nes.render(&mut host.screen);
        }
        host.screen.as_ptr()
    })
}

/// Draws both pattern tables as 256×128 RGBA in one of the eight palettes.
#[unsafe(no_mangle)]
pub extern "C" fn render_pattern_tables(palette: u8) -> *const u8 {
    host(|host| {
        if let Some(nes) = &host.console {
            render_patterns(nes, palette, &mut host.patterns);
        }
        host.patterns.as_ptr()
    })
}

/// Draws the four nametables as 512×480 RGBA.
#[unsafe(no_mangle)]
pub extern "C" fn render_name_tables() -> *const u8 {
    host(|host| {
        if let Some(nes) = &host.console {
            render_nametables(nes, &mut host.nametables);
        }
        host.nametables.as_ptr()
    })
}

/// Number of buffered audio samples: mono f32 at 44.1 kHz.
#[unsafe(no_mangle)]
pub extern "C" fn audio_len() -> usize {
    console(|nes| nes.bus.apu.samples().len())
}

#[unsafe(no_mangle)]
pub extern "C" fn audio_ptr() -> *const f32 {
    host(|host| {
        host.console
            .as_ref()
            .map_or(std::ptr::null(), |nes| nes.bus.apu.samples().as_ptr())
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn clear_audio() {
    console(|nes| nes.bus.apu.clear_samples());
}

/// Snapshot of the machine; returns its length in the output buffer.
#[unsafe(no_mangle)]
pub extern "C" fn save_state() -> usize {
    host(|host| {
        let state = host.console.as_mut().map(Nes::save_state);
        host.respond(state.unwrap_or_default())
    })
}

/// Restores the snapshot in the input buffer. Returns 0 on success, otherwise
/// the length of an error message.
#[unsafe(no_mangle)]
pub extern "C" fn load_state() -> usize {
    host(|host| {
        let data = std::mem::take(&mut host.input);
        let error = match &mut host.console {
            Some(nes) => nes.load_state(&data).err().map(|error| error.to_string()),
            None => Some("no cartridge inserted".into()),
        };
        error.map_or(0, |message| host.respond(message))
    })
}

/// Battery RAM for persistence; 0 when the cartridge has no battery.
#[unsafe(no_mangle)]
pub extern "C" fn export_battery() -> usize {
    host(|host| {
        let save = host
            .console
            .as_ref()
            .and_then(|nes| nes.bus.cart.battery_ram())
            .map(<[u8]>::to_vec);
        host.respond(save.unwrap_or_default())
    })
}

/// Restores battery RAM from the input buffer; returns whether it fitted.
#[unsafe(no_mangle)]
pub extern "C" fn import_battery() -> bool {
    host(|host| {
        let data = std::mem::take(&mut host.input);
        host.console
            .as_mut()
            .is_some_and(|nes| nes.bus.cart.load_battery_ram(&data))
    })
}

/// Registers, disassembly, palettes and sprites as JSON for the debugger.
#[unsafe(no_mangle)]
pub extern "C" fn inspect() -> usize {
    host(|host| {
        let json = host.console.as_ref().map(inspection);
        host.respond(json.unwrap_or_default())
    })
}

fn join<T>(items: impl IntoIterator<Item = T>, text: impl Fn(T) -> String) -> String {
    items.into_iter().map(text).collect::<Vec<_>>().join(",")
}

fn inspection(nes: &Nes) -> String {
    let (cpu, ppu, cart) = (&nes.cpu, &nes.bus.ppu, &nes.bus.cart);
    let code = join(nes.disassemble(LISTING), |line| {
        let bytes = &line.bytes[..usize::from(line.len)];
        format!(
            r#"{{"address":{},"bytes":{bytes:?},"text":"{}"}}"#,
            line.address, line.text
        )
    });
    let palette = join(ppu.palette(), |color| {
        let [r, g, b, _] = rgba(color, 0);
        format!(r##"{{"index":{color},"rgb":"#{r:02x}{g:02x}{b:02x}"}}"##)
    });
    let sprites = join(sprites(nes), |s| {
        format!("[{},{},{},{}]", s.y, s.tile, s.attributes, s.x)
    });
    let banks = join([0x8000, 0xa000, 0xc000, 0xe000], |addr| {
        cart.prg_bank_at(addr).to_string()
    });
    format!(
        concat!(
            r#"{{"a":{},"x":{},"y":{},"sp":{},"pc":{},"p":{},"jammed":{},"cycles":{},"#,
            r#""scanline":{},"dot":{},"ctrl":{},"mask":{},"status":{},"mirroring":"{:?}","#,
            r#""tallSprites":{},"levels":{:?},"banks":[{}],"code":[{}],"palette":[{}],"sprites":[{}]}}"#
        ),
        cpu.a,
        cpu.x,
        cpu.y,
        cpu.sp,
        cpu.pc,
        cpu.p,
        cpu.jammed,
        nes.bus.cycles(),
        ppu.scanline(),
        ppu.dot(),
        ppu.control(),
        ppu.mask(),
        ppu.status(),
        cart.mirroring(),
        ppu.tall_sprites(),
        nes.bus.apu.levels(),
        banks,
        code,
        palette,
        sprites,
    )
}
