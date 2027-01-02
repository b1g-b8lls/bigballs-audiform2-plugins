//! Six pianos with a choice of microphones: four rebuilt from real ones, two modelled

use keys_plugin::*;
use nice_plug::prelude::*;

mod panel;
use keys_plugin::panel_kit;

pub struct GrandPiano;

impl Instrument for GrandPiano {
    type Engine = keys_dsp::grand::Grand;
    const NAME: &'static str = "Vintage Grand";
    const DESCRIPTION: &'static str = "Six pianos with a choice of microphones: four rebuilt from real ones, two modelled";
    const VST3_ID: [u8; 16] = *b"b8KeysGrandPian1";
    const CLAP_ID: &'static str = "com.b1g-b8lls.grand-piano";
    const PANEL: &'static Panel = &panel::PANEL;
}

type Plug = Keys<GrandPiano>;
nice_export_clap!(Plug);
nice_export_vst3!(Plug);
