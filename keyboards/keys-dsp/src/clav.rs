//! An electric clavichord: a rubber tip pins each string to a metal anvil,
//! two magnetic pickups listen, and four rocker switches shape the tone.
//!
//! Behaviour follows the measurements of Gabrielli, Välimäki and others (2013):
//! one string per key from F1 to E6, wound below the 24th key, and a pitch that
//! falls three semitones as the yarn damps a released string.

use crate::common::*;
use crate::fx::{Drive, Phaser, Room};
use crate::modal::*;
use crate::spec::*;
use crate::{Control, Engine, BLOCK};

specs! {
    PICKUP = choice("pickup", "Pickups", &["Neck", "Bridge", "Both", "Out of phase"], 1);
    BRILL = switch("brilliant", "Brilliant", false);
    TREB = switch("treble", "Treble", true);
    MED = switch("medium", "Medium", true);
    SOFT = switch("soft", "Soft", false);
    MUTE = dial("mute", "Mute", 0.0);
    TOUCH = dial("touch", "Touch", 6.0);
    CLICK = dial("click", "Key noise", 4.0);
    WAH = choice("wah", "Wah", &["Off", "Mod wheel", "Auto"], 0);
    WAHAMT = dial("wah_range", "Wah range", 6.0);
    PHRATE = knob("phaser_rate", "Phaser rate", 0.05, 6.0, 0.4, " Hz", 0.4);
    PHASER = dial("phaser", "Phaser", 0.0);
    DRIVE = dial("drive", "Amp", 2.5);
    ROOM = dial("room", "Room", 1.5);
    TUNE = knob("tune", "Tune", -100.0, 100.0, 1.0, " ct", 0.0);
    VOL = dial("volume", "Volume", 7.0);
}

static INFO: Info = Info {
    name: "Vintage Funk Clav",
    low: 29,
    high: 88,
    params: SPECS,
    presets: &[
        Preset { name: "Funk bridge", values: &[] },
        Preset { name: "Bright strut", values: &[("pickup", 2.0), ("brilliant", 1.0), ("drive", 4.5), ("touch", 7.0)] },
        Preset { name: "Hollow quack", values: &[("pickup", 3.0), ("brilliant", 1.0), ("medium", 0.0), ("drive", 3.5)] },
        Preset { name: "Auto wah", values: &[("pickup", 2.0), ("wah", 2.0), ("wah_range", 7.0), ("drive", 4.0)] },
        Preset { name: "Wah pedal on mod wheel", values: &[("pickup", 1.0), ("wah", 1.0), ("drive", 4.0)] },
        Preset { name: "Muted bass", values: &[("pickup", 0.0), ("treble", 0.0), ("soft", 1.0), ("mute", 4.0), ("drive", 5.0), ("volume", 8.5)] },
        Preset { name: "Slow phaser", values: &[("pickup", 2.0), ("phaser", 8.0), ("phaser_rate", 0.25), ("room", 3.0)] },
        Preset { name: "Baroque", values: &[("pickup", 1.0), ("brilliant", 1.0), ("drive", 0.0), ("room", 5.0), ("touch", 3.0), ("volume", 6.0)] },
    ],
};

const VOICES: usize = 32;
/// Where each pickup sits, as a fraction of the string from the bridge.
const NECK: f32 = 0.205;
const BRIDGE: f32 = 0.085;

#[derive(Clone)]
struct Voice {
    bank: Bank,
    note: u8,
    held: bool,
    damped: bool,
    ringing: bool,
    fade: f32,
    fading: bool,
    age: u64,
}

pub struct Clav {
    sr: f32,
    p: [f32; SPECS.len()],
    voices: Vec<Voice>,
    clock: u64,
    pedal: bool,
    wheel: f32,
    mix: [Smooth; 2],
    eq: [Svf; 4],
    eq_on: [Smooth; 5],
    click: f32,
    click_step: f32,
    click_bp: Svf,
    wah: Svf,
    env: f32,
    drive: Drive,
    cab: OnePole,
    phaser: Phaser,
    room: Room,
    vol: Smooth,
    expression: f32,
    rng: Rng,
}

impl Clav {
    fn slot(&mut self, note: u8) -> usize {
        for v in self.voices.iter_mut().filter(|v| v.ringing && v.note == note) {
            v.fading = true;
            v.held = false;
        }
        if let Some(i) = self.voices.iter().position(|v| !v.ringing) {
            return i;
        }
        (0..VOICES).min_by_key(|&i| (self.voices[i].held, !self.voices[i].fading, self.voices[i].age)).unwrap_or(0)
    }

    fn damp(&mut self, i: usize) {
        let sr = self.sr;
        let v = &mut self.voices[i];
        if v.ringing && !v.damped {
            v.damped = true;
            let t = 0.16 * (-(v.note as f32 - 29.0) / 40.0).exp2();
            v.bank.retune((-3.0f32 / 12.0).exp2(), sr, |hz, _| t / (1.0 + hz / 2500.0));
            self.click = self.click.max(self.p[CLICK] * 0.0022);
        }
    }
}

impl Engine for Clav {
    const INFO: &'static Info = &INFO;

    fn new(sr: f32) -> Self {
        let voice = Voice { bank: Bank::default(), note: 0, held: false, damped: false, ringing: false, fade: 1.0, fading: false, age: 0 };
        Clav {
            sr,
            p: std::array::from_fn(|i| SPECS[i].default),
            voices: vec![voice; VOICES],
            clock: 0,
            pedal: false,
            wheel: 0.0,
            mix: [Smooth::new(0.0, 0.01, sr), Smooth::new(1.0, 0.01, sr)],
            // Brilliant, treble, medium, soft.
            eq: [Svf::new(2600.0, 0.8, sr), Svf::new(900.0, 0.7, sr), Svf::new(750.0, 0.55, sr), Svf::new(420.0, 0.7, sr)],
            eq_on: [Smooth::new(0.0, 0.01, sr); 5],
            click: 0.0,
            click_step: t60(0.014, sr),
            click_bp: Svf::new(900.0, 0.8, sr),
            wah: Svf::new(800.0, 3.5, sr),
            env: 0.0,
            drive: Drive::new(sr),
            cab: OnePole::new(7500.0, sr),
            phaser: Phaser::new(sr),
            room: Room::new(sr, 0.8),
            vol: Smooth::new(0.0, 0.03, sr),
            expression: 1.0,
            rng: Rng::new(3),
        }
    }

    fn set_params(&mut self, v: &[f32]) {
        self.p.copy_from_slice(v);
        let (neck, bridge) = [(1.0, 0.0), (0.0, 1.0), (0.75, 0.75), (1.1, -1.1)][v[PICKUP] as usize];
        self.mix[0].set(neck);
        self.mix[1].set(bridge * 1.25);
        let on = [v[BRILL], v[TREB], v[MED], v[SOFT]];
        let count: f32 = on.iter().sum();
        let norm = 1.0 / count.max(1.0).powf(0.35);
        for i in 0..4 {
            self.eq_on[i].set(on[i] * norm);
        }
        // All four switches up mutes the original. Here it bypasses the tone.
        self.eq_on[4].set(if count < 0.5 { 1.0 } else { 0.0 });
        self.phaser.set(v[PHRATE], v[PHASER]);
        self.drive.set(v[DRIVE]);
        self.room.set(v[ROOM]);
        self.vol.set(volume(v[VOL]) * self.expression);
    }

    fn note_on(&mut self, note: u8, vel: f32) {
        // Some slack at each end keeps wider parts playable.
        if !(21..=100).contains(&note) {
            return;
        }
        let i = self.slot(note);
        let p = self.p;
        let key = note as f32 - 29.0;
        let f0 = note_hz(note as f32) * cents(p[TUNE]);
        let wound = key < 23.0;
        // Inharmonicity jumps where the winding stops.
        let b = if wound { 3.0e-5 * (key / 11.0).exp2() } else { 4.0e-5 * ((key - 23.0) / 9.0).exp2() };
        let touch = p[TOUCH] / 6.0;
        let v = 0.7 + (vel - 0.7) * touch.min(1.4);
        let v = v.clamp(0.02, 1.15);
        let bright = 900.0 + 7500.0 * v * v;
        let level = 0.030 * db((v - 0.8) * 26.0) * db(-(key - 24.0) * 0.06);
        let mute = p[MUTE] / 10.0;
        let long = 14.0 * (-key / 17.0).exp2();
        let sr = self.sr;
        let voice = &mut self.voices[i];
        voice.bank.clear();
        let most = if note < 64 { 52 } else { 30 };
        for n in 1..=most {
            let nf = n as f32;
            let f = f0 * nf * ((1.0 + b * nf * nf) / (1.0 + b)).sqrt();
            if f > 13_000.0 {
                break;
            }
            let x = f / bright;
            // The tip sends a short velocity pulse along the string, so partials
            // start out nearly equal and in step; slower keys make a longer pulse.
            let amp = level / (1.0 + x * x) * nf.powf(if wound { -0.28 } else { -0.15 });
            let pi = std::f32::consts::PI;
            let (neck, bridge) = ((nf * pi * NECK).sin(), (nf * pi * BRIDGE).sin());
            let ripple = 1.0 + 0.35 * (nf * 2.4 + key).sin();
            let open = long * ripple / (1.0 + (f / 1300.0).powf(1.1));
            let t = open * (1.0 - mute).powi(3) + (0.35 / (1.0 + f / 900.0)) * mute;
            let m = Mode { hz: f, amp: amp * 0.8, phase: pi * 0.5, t60: t, left: neck, right: bridge };
            voice.bank.push(m, sr);
            if n <= 12 {
                let beat = 0.35 + 0.9 * ((nf * 3.3 + key * 0.7).sin() * 0.5 + 0.5);
                voice.bank.push(Mode { hz: f + beat, amp: amp * 0.22, t60: t * 1.3, ..m }, sr);
            }
        }
        self.clock += 1;
        voice.note = note;
        voice.held = true;
        voice.damped = false;
        voice.ringing = true;
        voice.fading = false;
        voice.fade = 1.0;
        voice.age = self.clock;
        self.click = self.click.max(p[CLICK] * 0.008 * v);
    }

    fn note_off(&mut self, note: u8) {
        for i in 0..VOICES {
            if self.voices[i].note == note && self.voices[i].held {
                self.voices[i].held = false;
                if !self.pedal {
                    self.damp(i);
                }
            }
        }
    }

    fn control(&mut self, c: Control) {
        match c {
            Control::Pedal(down) => {
                let lifted = self.pedal && !down;
                self.pedal = down;
                if lifted {
                    for i in 0..VOICES {
                        if !self.voices[i].held {
                            self.damp(i);
                        }
                    }
                }
            }
            Control::Wheel(w) => self.wheel = w,
            Control::Expression(x) => self.expression = x,
            Control::AllOff => {
                self.pedal = false;
                for i in 0..VOICES {
                    self.voices[i].held = false;
                    self.damp(i);
                }
            }
            _ => {}
        }
    }

    fn cut(&mut self) {
        self.control(Control::AllOff);
        self.voices.iter_mut().for_each(|v| v.ringing = false);
    }

    fn render(&mut self, left: &mut [f32], right: &mut [f32]) {
        let len = left.len();
        let (mut wn, mut wb): (Wide, Wide) = ([[0.0; 8]; BLOCK], [[0.0; 8]; BLOCK]);
        let (mut fa, mut fb) = ([0.0f32; BLOCK], [0.0f32; BLOCK]);
        for v in self.voices.iter_mut().filter(|v| v.ringing) {
            if v.fading {
                let (mut on, mut ob): (Wide, Wide) = ([[0.0; 8]; BLOCK], [[0.0; 8]; BLOCK]);
                v.bank.render(&mut on, &mut ob, len);
                for i in 0..len {
                    v.fade = (v.fade - 1.0 / (0.003 * self.sr)).max(0.0);
                    fa[i] += on[i].iter().sum::<f32>() * v.fade;
                    fb[i] += ob[i].iter().sum::<f32>() * v.fade;
                }
                if v.fade <= 0.0 {
                    v.ringing = false;
                }
            } else {
                v.bank.render(&mut wn, &mut wb, len);
            }
            if v.bank.is_empty() {
                v.ringing = false;
            }
        }
        collapse(&wn, left);
        collapse(&wb, right);
        let mode = self.p[WAH] as usize;
        let span = self.p[WAHAMT] / 10.0 * 3.6;
        for i in 0..len {
            let (neck, bridge) = (left[i] + fa[i], right[i] + fb[i]);
            let x = neck * self.mix[0].next() + bridge * self.mix[1].next();
            // A string close to a magnet pulls the waveform slightly lopsided.
            let x = x + 0.25 * x * x;
            let on: [f32; 5] = std::array::from_fn(|k| self.eq_on[k].next());
            let hp = self.eq[0].run(x).2 * 1.5;
            let tr = self.eq[1].run(x).2;
            let md = self.eq[2].run(x).1 * 1.5;
            let so = self.eq[3].run(x).0 * 1.3;
            let mut y = hp * on[0] + tr * on[1] + md * on[2] + so * on[3] + x * on[4];
            self.click *= self.click_step;
            y += self.click_bp.run(self.rng.bi() * self.click).1;
            if mode > 0 {
                let a = y.abs();
                self.env += (a - self.env) * if a > self.env { 0.02 } else { 0.000_25 };
                if i % 8 == 0 {
                    let pos = if mode == 1 { self.wheel } else { (self.env * 5.0).min(1.0) };
                    self.wah.set(360.0 * (pos * span).exp2(), 3.2, self.sr);
                }
                y = self.wah.run(y).1 * 1.1 + y * 0.12;
            }
            let y = self.cab.lp(self.drive.run(y * 2.4));
            left[i] = y;
            right[i] = y;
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
