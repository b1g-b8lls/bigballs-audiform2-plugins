//! The panel. The AudiForm 2 version compiles this same file.

use super::panel_kit::*;

const IVORY: Color = rgb(0xe4dcc8);

pub static PANEL: Panel = Panel {
    size: (1100.0, 420.0),
    title: "Funk Clav",
    tagline: "struck strings, two pickups, four rockers",
    theme: Theme {
        face: rgb(0x2a201b),
        face_low: rgb(0x171110),
        ink: rgb(0xf3ead8),
        dim: rgb(0xa0907c),
        accent: rgb(0xe8553a),
        wood: rgb(0x6d3b1e),
        knob: rgb(0x151212),
        cap: rgb(0x4a423d),
        pointer: rgb(0xf3ead8),
        inset: Some(rgb(0x1a1311)),
    },
    rows: &[
        (128.0, &[
            Group { title: "Pickups", rows: &[&[Item("pickup", Rotary)]] },
            Group { title: "Tone", rows: &[&[Item("brilliant", Rocker(IVORY)), Item("treble", Rocker(IVORY)), Item("medium", Rocker(IVORY)), Item("soft", Rocker(IVORY))]] },
            Group { title: "Strings", rows: &[&[Item("mute", Big), Item("touch", Knob), Item("click", Knob), Item("tune", Knob)]] },
        ]),
        (128.0, &[
            Group { title: "Wah", rows: &[&[Item("wah", Rotary), Item("wah_range", Knob)]] },
            Group { title: "Phaser", rows: &[&[Item("phaser", Knob), Item("phaser_rate", Knob)]] },
            Group { title: "Output", rows: &[&[Item("drive", Knob), Item("room", Knob), Item("volume", Big)]] },
        ]),
    ],
};
