//! The panel. The AudiForm 2 version compiles this same file.

use super::panel_kit::*;

const BLUE: Color = rgb(0x2f6fa8);
const ORANGE: Color = rgb(0xd8712a);

pub static PANEL: Panel = Panel {
    size: (1180.0, 622.0),
    title: "Ladder Mono",
    tagline: "three oscillators, one ladder filter, one note at a time",
    theme: Theme {
        face: rgb(0x2b2b2d),
        face_low: rgb(0x1b1b1d),
        ink: rgb(0xf2f0ea),
        dim: rgb(0x9a9892),
        accent: rgb(0xf08a3c),
        wood: rgb(0x8a5327),
        knob: rgb(0x121213),
        cap: rgb(0xb9b9b6),
        pointer: rgb(0xffffff),
        inset: None,
    },
    rows: &[
        (232.0, &[
            Group {
                title: "Controllers",
                rows: &[&[Item("tune", Knob), Item("glide", Knob)], &[Item("mod_mix", Knob), Item("osc_mod", Rocker(ORANGE)), Item("filter_mod", Rocker(ORANGE))]],
            },
            Group {
                title: "Oscillator bank",
                rows: &[
                    &[Item("range1", Rotary), Item("range2", Rotary), Item("tune2", Knob), Item("range3", Rotary), Item("tune3", Knob)],
                    &[Item("wave1", Rotary), Item("wave2", Rotary), Item("osc3_keys", Rocker(ORANGE)), Item("wave3", Rotary)],
                ],
            },
            Group {
                title: "Mixer",
                rows: &[&[Item("level1", Knob), Item("level2", Knob), Item("level3", Knob)], &[Item("noise", Knob), Item("pink", Rocker(BLUE)), Item("feedback", Knob)]],
            },
        ]),
        (232.0, &[
            Group {
                title: "Filter",
                rows: &[
                    &[Item("cutoff", Big), Item("emphasis", Big), Item("contour", Big), Item("key_follow1", Rocker(ORANGE)), Item("key_follow2", Rocker(ORANGE))],
                    &[Item("f_attack", Knob), Item("f_decay", Knob), Item("f_sustain", Knob)],
                ],
            },
            Group { title: "Loudness contour", rows: &[&[Item("a_attack", Knob), Item("a_decay", Knob), Item("a_sustain", Knob)], &[Item("decay_on", Rocker(rgb(0xe9e4d6)))]] },
            Group { title: "Output", rows: &[&[Item("volume", Big), Item("room", Knob)], &[Item("low_cut", Knob), Item("bass", Knob), Item("tone", Knob), Item("width", Knob)]] },
        ]),
    ],
};
