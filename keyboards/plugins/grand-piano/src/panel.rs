//! The panel. The AudiForm 2 version compiles this same file.

use super::panel_kit::*;

pub static PANEL: Panel = Panel {
    size: (1120.0, 410.0),
    title: "Vintage Grand",
    tagline: "real pianos, taken apart and rebuilt",
    theme: Theme {
        face: rgb(0x1c1a1b),
        face_low: rgb(0x0e0d0e),
        ink: rgb(0xf1e7cf),
        dim: rgb(0x9b8a66),
        accent: rgb(0xd9b25a),
        wood: rgb(0x2c1710),
        knob: rgb(0x8f7438),
        cap: rgb(0xd0ad5f),
        pointer: rgb(0x1a1208),
        inset: None,
    },
    rows: &[
        (126.0, &[
            Group { title: "Instrument", rows: &[&[Item("model", Rotary)]] },
            Group { title: "Touch", rows: &[&[Item("hard", Big), Item("dynamics", Knob), Item("knock", Knob)]] },
            Group { title: "Strings", rows: &[&[Item("decay", Knob), Item("detune", Knob), Item("resonance", Knob), Item("tune", Knob)]] },
        ]),
        (126.0, &[
            Group { title: "Microphones", rows: &[&[Item("mic", Rotary), Item("mic_place", Rotary), Item("mic_distance", Knob)]] },
            Group { title: "Sound", rows: &[&[Item("tone", Big), Item("drive", Knob)]] },
            Group { title: "Space", rows: &[&[Item("width", Knob), Item("room", Knob)]] },
            Group { title: "Output", rows: &[&[Item("volume", Big)]] },
        ]),
    ],
};
