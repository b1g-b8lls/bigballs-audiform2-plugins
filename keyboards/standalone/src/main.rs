//! cargo run --release -p standalone -- <organ|mono|grand|strings|clav> [options]

use keys_plugin::Keys;
use nice_plug::prelude::nice_export_standalone_with_args;

fn main() {
    let mut args: Vec<String> = std::env::args().collect();
    let which = if args.len() > 1 { args.remove(1) } else { String::new() };
    let args = args.into_iter();
    match which.as_str() {
        "organ" => nice_export_standalone_with_args::<Keys<tonewheel_organ::TonewheelOrgan>, _>(args),
        "mono" => nice_export_standalone_with_args::<Keys<ladder_mono::LadderMono>, _>(args),
        "grand" => nice_export_standalone_with_args::<Keys<grand_piano::GrandPiano>, _>(args),
        "strings" => nice_export_standalone_with_args::<Keys<string_machine::StringMachine>, _>(args),
        "clav" => nice_export_standalone_with_args::<Keys<funk_clav::FunkClav>, _>(args),
        _ => {
            eprintln!("Say which instrument: organ, mono, grand, strings or clav");
            return;
        }
    };
}
