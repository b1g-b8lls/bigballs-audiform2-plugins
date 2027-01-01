//! A divide-down string machine with a three-line ensemble chorus

use keys_plugin::*;
use nice_plug::prelude::*;

mod panel;
use keys_plugin::panel_kit;

pub struct StringMachine;

impl Instrument for StringMachine {
    type Engine = keys_dsp::strings::Strings;
    const NAME: &'static str = "Vintage String Machine";
    const DESCRIPTION: &'static str = "A divide-down string machine with a three-line ensemble chorus";
    const VST3_ID: [u8; 16] = *b"b8KeysStringMac1";
    const CLAP_ID: &'static str = "com.b1g-b8lls.string-machine";
    const PANEL: &'static Panel = &panel::PANEL;
}

type Plug = Keys<StringMachine>;
nice_export_clap!(Plug);
nice_export_vst3!(Plug);
