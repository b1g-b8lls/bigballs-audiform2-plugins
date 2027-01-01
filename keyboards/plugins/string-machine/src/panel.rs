//! The panel. The AudiForm 2 version compiles this same file.

use super::panel_kit::*;

pub static PANEL: Panel = Panel {
    size: (1060.0, 420.0),
    title: "String Machine",
    tagline: "every key at once, through a three-line ensemble",
    theme: Theme {
        face: rgb(0x23262a),
        face_low: rgb(0x15171a),
        ink: rgb(0xf0ece2),
        dim: rgb(0x8f959b),
        accent: rgb(0xff8f4a),
        wood: rgb(0x8c5a2e),
        knob: rgb(0x17181a),
        cap: rgb(0xc9ccce),
        pointer: rgb(0xff8f4a),
        inset: Some(rgb(0x191b1e)),
    },
    rows: &[
        (128.0, &[
            Group { title: "Bass", rows: &[&[Item("contrabass", Tab(rgb(0x2f6b8f))), Item("cello", Tab(rgb(0x2f6b8f))), Item("bass_volume", Knob)]] },
            Group { title: "Strings", rows: &[&[Item("viola", Tab(rgb(0xe6dcc6))), Item("violin", Tab(rgb(0xe6dcc6)))]] },
            Group { title: "Brass", rows: &[&[Item("trumpet", Tab(rgb(0xc5522d))), Item("horn", Tab(rgb(0xc5522d)))]] },
            Group { title: "Keys", rows: &[&[Item("crescendo", Knob), Item("sustain", Knob), Item("bright", Knob)]] },
        ]),
        (128.0, &[
            Group { title: "Ensemble", rows: &[&[Item("ensemble", Tab(rgb(0xd9a441))), Item("ensemble_depth", Knob), Item("width", Knob)]] },
            Group { title: "Phaser", rows: &[&[Item("phaser", Knob), Item("phaser_rate", Knob)]] },
            Group { title: "Output", rows: &[&[Item("tune", Knob), Item("room", Knob), Item("volume", Big)]] },
        ]),
    ],
};
