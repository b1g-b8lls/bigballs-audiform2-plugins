//! An electric clavichord with two pickups, tone rockers, mute, wah and phaser

use keys_plugin::*;
use nice_plug::prelude::*;

mod panel;
use keys_plugin::panel_kit;

pub struct FunkClav;

impl Instrument for FunkClav {
    type Engine = keys_dsp::clav::Clav;
    const NAME: &'static str = "Vintage Funk Clav";
    const DESCRIPTION: &'static str = "An electric clavichord with two pickups, tone rockers, mute, wah and phaser";
    const VST3_ID: [u8; 16] = *b"b8KeysFunkyClav1";
    const CLAP_ID: &'static str = "com.b1g-b8lls.funk-clav";
    const PANEL: &'static Panel = &panel::PANEL;
}

type Plug = Keys<FunkClav>;
nice_export_clap!(Plug);
nice_export_vst3!(Plug);
