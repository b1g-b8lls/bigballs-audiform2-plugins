//! A divide-down string machine with a three-line ensemble chorus

use keys_af2::{keys_dsp, panel_kit, Instrument, Native, Panel};

#[path = "../../../plugins/string-machine/src/panel.rs"]
mod panel;

pub struct StringMachine;

impl Instrument for StringMachine {
    type Engine = keys_dsp::strings::Strings;
    const ID: &'static str = "com.b1g-b8lls.string-machine";
    const NAME: &'static str = "Vintage String Machine";
    const PANEL: &'static Panel = &panel::PANEL;
}

af2_plugin::export!(Native<StringMachine>);
