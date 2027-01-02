//! Writes Descant's starting presets as AudiForm 2 preset files.
//!
//!     cargo run -p descant --example presets -- [out_dir]

use af2_plugin::Plugin;
use descant::{preset_values, Descant, PRESETS};

fn main() -> std::io::Result<()> {
    let dir = std::path::PathBuf::from(std::env::args().nth(1).unwrap_or_else(|| "descant/presets".into()));
    std::fs::create_dir_all(&dir)?;
    let params = Descant::params();
    for (name, s) in PRESETS {
        let body: Vec<String> =
            preset_values(&s).iter().map(|(id, v)| format!("    \"p{id}\": {}", params[*id as usize].normalize(*v))).collect();
        let text = format!("{{\n  \"name\": \"Descant\",\n  \"params\": {{\n{}\n  }},\n  \"plugin\": \"{}\"\n}}\n", body.join(",\n"), Descant::INFO.id);
        let file = dir.join(format!("{name}.af2preset"));
        std::fs::write(&file, text)?;
        println!("wrote {}", file.display());
    }
    Ok(())
}
