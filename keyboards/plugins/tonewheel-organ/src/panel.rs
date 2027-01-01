//! The panel. The AudiForm 2 version compiles this same file.

use super::panel_kit::*;

const BROWN: Color = rgb(0x6b3a22);
const WHITE: Color = rgb(0xe8e0cf);
const BLACK: Color = rgb(0x2a2624);

pub static PANEL: Panel = Panel {
    size: (1060.0, 520.0),
    title: "Tonewheel Organ",
    tagline: "91 wheels, nine drawbars and a rotary speaker",
    theme: Theme {
        face: rgb(0x3b2416),
        face_low: rgb(0x26160d),
        ink: rgb(0xf0e4cc),
        dim: rgb(0xa98f6e),
        accent: rgb(0xf0a63c),
        wood: rgb(0x7a4522),
        knob: rgb(0x1f1b19),
        cap: rgb(0x3a3431),
        pointer: rgb(0xf3ead6),
        inset: Some(rgb(0x1d120b)),
    },
    rows: &[
        (222.0, &[
            Group {
                title: "Drawbars",
                rows: &[&[
                    Item("d16", Bar(BROWN)), Item("d5_13", Bar(BROWN)), Item("d8", Bar(WHITE)), Item("d4", Bar(WHITE)), Item("d2_23", Bar(BLACK)),
                    Item("d2", Bar(WHITE)), Item("d1_35", Bar(BLACK)), Item("d1_13", Bar(BLACK)), Item("d1", Bar(WHITE)),
                ]],
            },
            Group {
                title: "Percussion",
                rows: &[
                    &[Item("perc", Tab(rgb(0x8c2f22))), Item("perc_soft", Tab(BLACK))],
                    &[Item("perc_fast", Tab(BLACK)), Item("perc_third", Tab(BLACK))],
                ],
            },
            Group { title: "Scanner", rows: &[&[Item("vibrato", Rotary)], &[Item("click", Knob), Item("leakage", Knob)]] },
            Group { title: "Rotary speaker", rows: &[&[Item("rotor", Rotary)], &[Item("mics", Knob)]] },
        ]),
        (126.0, &[
            Group { title: "Output", rows: &[&[Item("tune", Knob), Item("drive", Knob), Item("room", Knob), Item("volume", Big)]] },
        ]),
    ],
};
