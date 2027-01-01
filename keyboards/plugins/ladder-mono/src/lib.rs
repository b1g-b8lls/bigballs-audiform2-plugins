//! A three-oscillator mono synthesizer with a ladder filter

use keys_plugin::*;
use nice_plug::prelude::*;

mod panel;
use keys_plugin::panel_kit;

pub struct LadderMono;

impl Instrument for LadderMono {
    type Engine = keys_dsp::mono::Mono;
    const NAME: &'static str = "Vintage Ladder Mono";
    const DESCRIPTION: &'static str = "A three-oscillator mono synthesizer with a ladder filter";
    const VST3_ID: [u8; 16] = *b"b8KeysLadderMon1";
    const CLAP_ID: &'static str = "com.b1g-b8lls.ladder-mono";
    const PANEL: &'static Panel = &panel::PANEL;
}

type Plug = Keys<LadderMono>;
nice_export_clap!(Plug);
nice_export_vst3!(Plug);
