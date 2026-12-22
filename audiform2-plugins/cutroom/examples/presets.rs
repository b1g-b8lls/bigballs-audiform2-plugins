//! Writes Cutroom's starting presets as AudiForm 2 preset files.
//!
//!     cargo run -p cutroom --example presets -- [out_dir]
//!
//! Each file holds every parameter, normalised 0..1 under its key `p<id>`,
//! as AudiForm 2's Save Preset writes them. install.sh copies them into
//! `<plug-ins folder>/presets/com.b1g-b8lls.cutroom/`.

use af2_plugin::Plugin;
use cutroom::{values_for, Cutroom};
use cutroom_dsp::chain::{ChainSettings, Voicing, PRESETS};

fn main() -> std::io::Result<()> {
    let dir = std::path::PathBuf::from(std::env::args().nth(1).unwrap_or_else(|| "cutroom/presets".into()));
    std::fs::create_dir_all(&dir)?;
    let params = Cutroom::params();
    let mut all: Vec<(String, ChainSettings)> =
        PRESETS.iter().map(|(p, name)| (name.to_string(), ChainSettings::preset(*p))).collect();
    all.push(("West Coast '65 defaults".into(), ChainSettings::voiced(Voicing::WestCoast65)));
    all.push(("London '65 defaults".into(), ChainSettings::voiced(Voicing::London65)));
    for (name, s) in all {
        let body: Vec<String> = values_for(&s)
            .iter()
            .map(|(id, v)| format!("    \"p{id}\": {}", params[*id as usize].normalize(*v)))
            .collect();
        let text = format!(
            "{{\n  \"name\": \"Cutroom\",\n  \"params\": {{\n{}\n  }},\n  \"plugin\": \"{}\"\n}}\n",
            body.join(",\n"),
            Cutroom::INFO.id
        );
        let file = dir.join(format!("{}.af2preset", name.replace('\'', "")));
        std::fs::write(&file, text)?;
        println!("wrote {}", file.display());
    }
    Ok(())
}
