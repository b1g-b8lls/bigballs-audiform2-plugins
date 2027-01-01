//! A tonewheel organ with drawbars, percussion, scanner vibrato and a rotary speaker

use keys_plugin::*;
use nice_plug::prelude::*;

mod panel;
use keys_plugin::panel_kit;

pub struct TonewheelOrgan;

impl Instrument for TonewheelOrgan {
    type Engine = keys_dsp::organ::Organ;
    const NAME: &'static str = "Vintage Tonewheel Organ";
    const DESCRIPTION: &'static str = "A tonewheel organ with drawbars, percussion, scanner vibrato and a rotary speaker";
    const VST3_ID: [u8; 16] = *b"b8KeysToneWheel1";
    const CLAP_ID: &'static str = "com.b1g-b8lls.tonewheel-organ";
    const PANEL: &'static Panel = &panel::PANEL;
}

type Plug = Keys<TonewheelOrgan>;
nice_export_clap!(Plug);
nice_export_vst3!(Plug);
