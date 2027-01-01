//! A divide-down string machine: twelve master tones, halved into octaves,
//! so every key can sound at once, and a three-line chorus to make a section
//! of it.

use crate::common::*;
use crate::fx::{Delay, Phaser, Room};
use crate::spec::*;
use crate::{Control, Engine};

specs! {
    CBASS = switch("contrabass", "Contrabass", false);
    CELLO = switch("cello", "Cello", true);
    VIOLA = switch("viola", "Viola", true);
    VIOLIN = switch("violin", "Violin", true);
    TRUMPET = switch("trumpet", "Trumpet", false);
    HORN = switch("horn", "Horn", false);
    BASSVOL = dial("bass_volume", "Bass volume", 6.0);
    CRESC = dial("crescendo", "Crescendo", 2.5);
    SUST = dial("sustain", "Sustain", 4.0);
    ENS = switch("ensemble", "Ensemble", true);
    DEPTH = dial("ensemble_depth", "Depth", 6.0);
    WIDTH = dial("width", "Width", 7.0);
    BRIGHT = dial("bright", "Brightness", 5.0);
    PHRATE = knob("phaser_rate", "Phaser rate", 0.05, 6.0, 0.4, " Hz", 0.25);
    PHASER = dial("phaser", "Phaser", 0.0);
    ROOM = dial("room", "Room", 3.0);
    TUNE = knob("tune", "Tune", -100.0, 100.0, 1.0, " ct", 0.0);
    VOL = dial("volume", "Volume", 7.0);
}

static INFO: Info = Info {
    name: "Vintage String Machine",
    low: 36,
    high: 84,
    params: SPECS,
    presets: &[
        Preset { name: "String section", values: &[] },
        Preset { name: "High violins", values: &[("cello", 0.0), ("viola", 0.0), ("crescendo", 3.5), ("sustain", 6.0), ("room", 5.0)] },
        Preset { name: "Low cellos", values: &[("contrabass", 1.0), ("violin", 0.0), ("bass_volume", 8.0), ("bright", 4.0)] },
        Preset { name: "Brass choir", values: &[("viola", 0.0), ("violin", 0.0), ("trumpet", 1.0), ("horn", 1.0), ("crescendo", 1.5), ("sustain", 2.0)] },
        Preset { name: "Slow phased sky", values: &[("phaser", 8.0), ("phaser_rate", 0.12), ("crescendo", 6.5), ("sustain", 8.0), ("ensemble_depth", 7.0), ("room", 7.0)] },
        Preset { name: "Disco stabs", values: &[("crescendo", 0.5), ("sustain", 1.5), ("bright", 7.0), ("cello", 0.0)] },
        Preset { name: "Everything on", values: &[("contrabass", 1.0), ("trumpet", 1.0), ("horn", 1.0), ("room", 4.0)] },
        Preset { name: "Raw dividers", values: &[("ensemble", 0.0), ("room", 0.0), ("sustain", 1.0)] },
    ],
};

/// What a top-octave chip divides its 2 MHz clock by, C to B.
const DIVIDE: [f64; 12] = [478.0, 451.0, 426.0, 402.0, 379.0, 358.0, 338.0, 319.0, 301.0, 284.0, 268.0, 253.0];

pub fn divider_hz(note: usize) -> f64 {
    2_000_240.0 / DIVIDE[note % 12] * 2f64.powi(note as i32 / 12 - 9)
}

#[inline]
fn saw(p: f32, dt: f32) -> f32 {
    let b = if p < dt {
        let x = p / dt;
        x + x - x * x - 1.0
    } else if p > 1.0 - dt {
        let x = (p - 1.0) / dt;
        x * x + x + x + 1.0
    } else {
        0.0
    };
    2.0 * p - 1.0 - b
}

pub struct Strings {
    sr: f32,
    p: [f32; SPECS.len()],
    /// One per pitch class, running at the octave of MIDI notes 24 to 35.
    phase: [f64; 12],
    step: [f64; 12],
    held: [bool; 49],
    env: [f32; 49],
    pedal: bool,
    /// contrabass, cello, viola, violin, trumpet, horn
    tab: [Smooth; 6],
    f_bass: [Svf; 2],
    f_cello: Svf,
    f_viola: (OnePole, Svf),
    f_violin: (OnePole, Svf),
    f_trumpet: [Svf; 2],
    f_horn: [Svf; 2],
    lines: Delay,
    pre: OnePole,
    post: [OnePole; 3],
    lfo: (f32, f32),
    ens: Smooth,
    depth: Smooth,
    width: Smooth,
    shelf: [OnePole; 2],
    phaser: Phaser,
    room: Room,
    vol: Smooth,
    expression: f32,
    tuned: f32,
}

impl Strings {
    fn tune(&mut self, ct: f32) {
        self.tuned = ct;
        for pc in 0..12 {
            self.step[pc] = divider_hz(24 + pc) * 2f64.powf(ct as f64 / 1200.0) / self.sr as f64;
        }
    }
}

impl Engine for Strings {
    const INFO: &'static Info = &INFO;

    fn new(sr: f32) -> Self {
        let mut s = Strings {
            sr,
            p: std::array::from_fn(|i| SPECS[i].default),
            phase: std::array::from_fn(|i| (i as f64 * 0.377).fract()),
            step: [0.0; 12],
            held: [false; 49],
            env: [0.0; 49],
            pedal: false,
            tab: [Smooth::new(0.0, 0.01, sr); 6],
            f_bass: [Svf::new(260.0, 0.8, sr), Svf::new(520.0, 0.7, sr)],
            f_cello: Svf::new(1100.0, 0.9, sr),
            f_viola: (OnePole::new(330.0, sr), Svf::new(3800.0, 0.8, sr)),
            f_violin: (OnePole::new(700.0, sr), Svf::new(6200.0, 0.8, sr)),
            f_trumpet: [Svf::new(1350.0, 1.6, sr), Svf::new(3200.0, 0.7, sr)],
            f_horn: [Svf::new(480.0, 1.1, sr), Svf::new(900.0, 0.7, sr)],
            lines: Delay::new((0.03 * sr) as usize),
            pre: OnePole::new(9000.0, sr),
            post: [OnePole::new(8500.0, sr); 3],
            lfo: (0.0, 0.0),
            ens: Smooth::new(1.0, 0.03, sr),
            depth: Smooth::new(0.6, 0.05, sr),
            width: Smooth::new(0.7, 0.05, sr),
            shelf: [OnePole::new(1800.0, sr); 2],
            phaser: Phaser::new(sr),
            room: Room::new(sr, 1.7),
            vol: Smooth::new(0.0, 0.03, sr),
            expression: 1.0,
            tuned: 0.0,
        };
        s.tune(0.0);
        s
    }

    fn set_params(&mut self, v: &[f32]) {
        self.p.copy_from_slice(v);
        if v[TUNE] != self.tuned {
            self.tune(v[TUNE]);
        }
        for i in 0..6 {
            self.tab[i].set(v[CBASS + i]);
        }
        self.ens.set(v[ENS]);
        self.depth.set(v[DEPTH] / 6.0);
        self.width.set(v[WIDTH] / 10.0);
        self.phaser.set(v[PHRATE], v[PHASER]);
        self.room.set(v[ROOM]);
        self.vol.set(volume(v[VOL]) * self.expression);
    }

    fn note_on(&mut self, note: u8, _vel: f32) {
        if (36..=84).contains(&note) {
            self.held[note as usize - 36] = true;
        }
    }

    fn note_off(&mut self, note: u8) {
        if (36..=84).contains(&note) {
            self.held[note as usize - 36] = false;
        }
    }

    fn control(&mut self, c: Control) {
        match c {
            Control::Pedal(p) => self.pedal = p,
            Control::Expression(x) => self.expression = x,
            Control::AllOff => {
                self.held = [false; 49];
                self.pedal = false;
            }
            _ => {}
        }
    }

    fn cut(&mut self) {
        self.control(Control::AllOff);
        self.env = [0.0; 49];
    }

    fn render(&mut self, left: &mut [f32], right: &mut [f32]) {
        let sr = self.sr;
        let attack = pole(0.0025 * (self.p[CRESC] * 0.85).exp2(), sr);
        let hold = if self.pedal { 2.0 } else { 1.0 };
        let release = pole(0.012 * (self.p[SUST] * 0.66).exp2() * hold, sr);
        let bass_gain = volume(self.p[BASSVOL]) * 1.1;
        let tone = (self.p[BRIGHT] - 5.0) / 5.0;
        let high = db(tone * 9.0);
        let (slow, fast) = (0.6 / sr, 6.0 / sr);
        for (l, r) in left.iter_mut().zip(right.iter_mut()) {
            for (p, s) in self.phase.iter_mut().zip(self.step) {
                *p += s;
                if *p >= 1.0 {
                    *p -= 1.0;
                }
            }
            let (mut b16, mut b8, mut t8, mut t4) = (0.0f32, 0.0f32, 0.0f32, 0.0f32);
            for key in 0..49 {
                let (e, held) = (self.env[key], self.held[key]);
                if !held && e < 1e-5 {
                    self.env[key] = 0.0;
                    continue;
                }
                let e = e + if held { (1.0 - e) * attack } else { -e * release };
                self.env[key] = e;
                let (pc, oct) = (key % 12, key / 12);
                let at = |o: usize| {
                    let m = (1u32 << o) as f64;
                    saw((self.phase[pc] * m).fract() as f32, (self.step[pc] * m) as f32)
                };
                let (eight, four) = (at(oct + 1), at(oct + 2));
                t8 += eight * e;
                t4 += four * e;
                // The bottom twenty keys also feed the bass voices.
                if key < 20 {
                    b16 += at(oct) * e;
                    b8 += eight * e;
                }
            }
            let tab: [f32; 6] = std::array::from_fn(|i| self.tab[i].next());
            let b16 = self.f_bass[0].run(b16).0;
            let cb = self.f_bass[1].run(b16).0 * 1.5;
            let ce = self.f_cello.run(b8).0 * 0.9;
            let va = self.f_viola.1.run(self.f_viola.0.hp(t8)).0;
            let vn = self.f_violin.1.run(self.f_violin.0.hp(t4)).0 * 0.95;
            let buzz = self.f_trumpet[0].run(t8).1;
            let tr = self.f_trumpet[1].run(buzz).0 * 0.9;
            let round = self.f_horn[0].run(t8).0;
            let hn = self.f_horn[1].run(round).0 * 0.95;
            let x = ((cb * tab[0] + ce * tab[1]) * bass_gain + va * tab[2] + vn * tab[3] + tr * tab[4] + hn * tab[5]) * 0.042;

            self.lines.push(self.pre.lp(x));
            self.lfo.0 = (self.lfo.0 + slow).fract();
            self.lfo.1 = (self.lfo.1 + fast).fract();
            let depth = self.depth.next();
            let mut wet = [0.0f32; 3];
            for (i, w) in wet.iter_mut().enumerate() {
                let third = i as f32 / 3.0;
                let s = sine(self.lfo.0 + third) * 0.0019 + sine(self.lfo.1 + third) * 0.000_13;
                *w = self.post[i].lp(self.lines.tap((0.0055 + s * depth) * sr));
            }
            let w = self.width.next();
            let mono = (wet[0] + wet[1] + wet[2]) * 0.55;
            let side = (wet[0] - wet[2]) * 0.55 * w;
            let on = self.ens.next();
            let ol = x * (1.0 - on) + (mono + side) * on;
            let or = x * (1.0 - on) + (mono - side) * on;
            for (ch, (out, y)) in [(l, ol), (r, or)].into_iter().enumerate() {
                let low = self.shelf[ch].lp(y);
                *out = low + (y - low) * high;
            }
        }
        self.phaser.run(left, right);
        self.room.run(left, right);
        for (l, r) in left.iter_mut().zip(right.iter_mut()) {
            let g = self.vol.next();
            *l *= g;
            *r *= g;
        }
    }
}

/// Sine of a phase in cycles, close enough for a slow modulator.
#[inline]
fn sine(phase: f32) -> f32 {
    let p = phase.fract() * 2.0 - 1.0;
    let y = 4.0 * p * (1.0 - p.abs());
    -(0.225 * (y * y.abs() - y) + y)
}
