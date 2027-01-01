# RUSTNES WASM

An NES emulator written in Rust and compiled to WebAssembly, with a CRT television, ten seconds of rewind, a live hardware debugger and three original homebrew games.

**Play it: https://yassinsolim.github.io/rustnes-wasm/**

![Galactic Vanguard running beside the hardware debugger](docs/screenshot.png)

## Games

All three are written in 6502 assembly in this repository and assembled by its own assembler, which also draws their tiles from text. The finished cartridges are in [`roms/`](roms).

| Game | What it is | Controls |
| --- | --- | --- |
| Galactic Vanguard | Space shooter over a scrolling star field | D-pad flies, A fires, Start pauses |
| Neon Dodger Arena | Grab gems and dodge orbs | D-pad moves, A dashes |
| 2A03 Chiptune & Sprite Studio | Play the sound chip | D-pad note and chord, A arpeggio, B bass, Select crash, Start drums |

You can also load your own `.nes` file with the button or by dropping it on the page. It is read in the browser and never uploaded.

## Controls

| Key | Action |
| --- | --- |
| Arrows | D-pad |
| X, Z | A, B |
| Enter, Shift | Start, Select |
| Backspace (held) | Rewind |
| Tab (held) | 4× speed |
| F5, F8 | Save state, load state |
| P, N, M | Pause, step one opcode, mute |

Gamepads work, and so do the on-screen buttons by touch.

## What is emulated

- **CPU:** official and unofficial 6502 opcodes, with NMI, IRQ and DMA timing.
- **Video:** the 2C02 runs dot by dot, so changes in the middle of a line work. Sprite 0 hit, sprite overflow and its bug are included.
- **Sound:** two pulse channels, triangle, noise and DMC samples, mixed to 44.1 kHz.
- **Cartridges:** NROM, MMC1, UxROM, CNROM and MMC3, as iNES files.
- **Debugger:** disassembly from PC, registers and flags, both pattern tables, all four nametables, palette RAM, sprites and sound levels.

### Accuracy

97 of 102 test ROMs from the [nes-test-roms](https://github.com/christopherpow/nes-test-roms) collection pass. They cover the CPU, PPU, sound, DMA and MMC3, and are not included here. The other five:

| ROM | Result |
| --- | --- |
| `6-MMC3_alt`, `5.MMC3_rev_A` | Fail: they test an older MMC3 revision that behaves differently from the one emulated |
| `power_up_palette` | Fails: it expects the power-up colours of its author's own console |
| `double_2007_read` | Fails: two reads of `$2007` in consecutive cycles give different data on hardware |
| `mmc1_a12` | Has no result that can be checked automatically |

Known limits: NTSC only, and no expansion audio.

## Build

You need Rust (stable) and Node.js 24.

```sh
cd web
npm ci
npm run dev
```

`npm run build` writes the static site to `web/dist`.

## Test

```sh
cargo test --workspace
cd web
npm test
npm run build && npm run e2e
```

After changing a game, run `cargo run -p rustnes-roms --example export` to update `roms/`. To run test ROMs: `cargo run --release -p rustnes-core --example conformance -- FILES...`

## Layout

| Path | Contents |
| --- | --- |
| `crates/rustnes-core` | The emulator, without dependencies |
| `crates/rustnes-roms` | The assembler and the three games in `asm/` |
| `crates/rustnes-wasm` | The WebAssembly interface |
| `web` | The page: TypeScript, WebGL 2 and an audio worklet |

## License

[MIT](LICENSE). NES is a trademark of Nintendo, which has no connection to this project.
