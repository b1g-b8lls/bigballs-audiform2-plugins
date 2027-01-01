//! A three-oscillator mono synthesizer with a ladder filter

use keys_af2::{keys_dsp, panel_kit, Instrument, Native, Panel};

#[path = "../../../plugins/ladder-mono/src/panel.rs"]
mod panel;

pub struct LadderMono;

impl Instrument for LadderMono {
    type Engine = keys_dsp::mono::Mono;
    const ID: &'static str = "com.b1g-b8lls.ladder-mono";
    const NAME: &'static str = "Vintage Ladder Mono";
    const PANEL: &'static Panel = &panel::PANEL;
}

af2_plugin::export!(Native<LadderMono>);
