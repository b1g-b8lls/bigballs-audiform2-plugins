//! Writes Ambit's starting presets as AudiForm 2 preset files.
//!
//!     cargo run -p ambit --example presets -- [out_dir]

use af2_plugin::Plugin;
use ambit::{values_for, Ambit, PRESETS};

fn main() -> std::io::Result<()> {
    let dir = std::path::PathBuf::from(std::env::args().nth(1).unwrap_or_else(|| "ambit/presets".into()));
    std::fs::create_dir_all(&dir)?;
    let params = Ambit::params();
    for (name, s, bypass) in PRESETS {
        let body: Vec<String> =
            values_for(&s, bypass).iter().map(|(id, v)| format!("    \"p{id}\": {}", params[*id as usize].normalize(*v))).collect();
        let text = format!("{{\n  \"name\": \"Ambit\",\n  \"params\": {{\n{}\n  }},\n  \"plugin\": \"{}\"\n}}\n", body.join(",\n"), Ambit::INFO.id);
        let file = dir.join(format!("{name}.af2preset"));
        std::fs::write(&file, text)?;
        println!("wrote {}", file.display());
    }
    Ok(())
}
