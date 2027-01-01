//! An electric clavichord with two pickups, tone rockers, mute, wah and phaser

use keys_af2::{keys_dsp, panel_kit, Instrument, Native, Panel};

#[path = "../../../plugins/funk-clav/src/panel.rs"]
mod panel;

pub struct FunkClav;

impl Instrument for FunkClav {
    type Engine = keys_dsp::clav::Clav;
    const ID: &'static str = "com.b1g-b8lls.funk-clav";
    const NAME: &'static str = "Vintage Funk Clav";
    const PANEL: &'static Panel = &panel::PANEL;
}

af2_plugin::export!(Native<FunkClav>);
