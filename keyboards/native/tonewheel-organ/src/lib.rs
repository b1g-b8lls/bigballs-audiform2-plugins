//! A tonewheel organ with drawbars, percussion, scanner vibrato and a rotary speaker

use keys_af2::{keys_dsp, panel_kit, Instrument, Native, Panel};

#[path = "../../../plugins/tonewheel-organ/src/panel.rs"]
mod panel;

pub struct TonewheelOrgan;

impl Instrument for TonewheelOrgan {
    type Engine = keys_dsp::organ::Organ;
    const ID: &'static str = "com.b1g-b8lls.tonewheel-organ";
    const NAME: &'static str = "Vintage Tonewheel Organ";
    const PANEL: &'static Panel = &panel::PANEL;
}

af2_plugin::export!(Native<TonewheelOrgan>);
