//! Writes the assembled cartridges to `roms/`:
//! `cargo run -p rustnes-roms --example export`

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../../roms");
    std::fs::create_dir_all(dir)?;
    for game in &rustnes_roms::HOMEBREW {
        let path = format!("{dir}/{}.nes", game.id);
        let rom = game
            .build()
            .map_err(|error| format!("{}: {error}", game.id))?;
        std::fs::write(&path, rom)?;
        println!("{path}");
    }
    Ok(())
}
