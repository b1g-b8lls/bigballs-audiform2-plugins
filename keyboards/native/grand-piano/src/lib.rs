//! A modelled hammer-and-string piano: concert grand, studio upright and felt upright

use keys_af2::{keys_dsp, panel_kit, Instrument, Native, Panel};

#[path = "../../../plugins/grand-piano/src/panel.rs"]
mod panel;

pub struct GrandPiano;

impl Instrument for GrandPiano {
    type Engine = keys_dsp::grand::Grand;
    const ID: &'static str = "com.b1g-b8lls.grand-piano";
    const NAME: &'static str = "Vintage Grand";
    const PANEL: &'static Panel = &panel::PANEL;
}

af2_plugin::export!(Native<GrandPiano>);
