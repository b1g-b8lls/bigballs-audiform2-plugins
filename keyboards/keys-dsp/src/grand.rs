//! Six pianos.
//!
//! Four are real ones taken apart: see `measured`. The studio and felt uprights are modelled. When the engine loads it simulates, for every key and at six hammer speeds,
//! a felt hammer hitting a stiff string, and keeps how strongly each partial
//! was set ringing. String and hammer data for C2, C4 and C7 are the ones
//! Chaigne and Askenfelt published in 1994; other keys are interpolated.
//! Decay times, soundboard colour and levels are set by ear-plausible curves.

use crate::common::*;
use crate::fx::{Drive, Room};
use crate::mics::{self, Mics};
use crate::measured::{self, Blow, Piano, Ring};
use crate::modal::*;
use crate::spec::*;
use crate::{Control, Engine, BLOCK};
use std::sync::OnceLock;

specs! {
    MODEL = choice("model", "Piano", &["Concert grand", "Studio upright", "Felt upright", "Tack upright", "Recital grand", "Home upright"], 0);
    HARD = dial("hard", "Hammers", 5.0);
    TONE = dial("tone", "Tone", 5.0);
    DYN = dial("dynamics", "Dynamics", 6.0);
    DECAY = dial("decay", "Sustain", 5.0);
    DETUNE = knob("detune", "Detune", 0.0, 30.0, 0.5, " ct", 0.6);
    SYMP = dial("resonance", "Resonance", 4.0);
    KNOCK = dial("knock", "Mechanics", 3.0);
    WIDTH = dial("width", "Width", 6.0);
    DRIVE = dial("drive", "Warmth", 0.0);
    ROOM = dial("room", "Room", 1.5);
    TUNE = knob("tune", "Tune", -100.0, 100.0, 1.0, " ct", 0.0);
    VOL = dial("volume", "Volume", 7.0);
    MIC = choice("mic", "Mic type", mics::KINDS, 0);
    PLACE = choice("mic_place", "Mic position", mics::PLACES, 0);
    FAR = dial("mic_distance", "Distance", 0.0);
}

static INFO: Info = Info {
    name: "Vintage Grand",
    low: 21,
    high: 108,
    params: SPECS,
    presets: &[
        Preset { name: "Studio grand", values: &[] },
        Preset { name: "Bright pop grand", values: &[("hard", 7.5), ("tone", 7.0), ("dynamics", 4.5), ("drive", 2.0), ("room", 2.0)] },
        Preset { name: "Mellow ballad", values: &[("hard", 3.0), ("tone", 3.5), ("resonance", 6.0), ("room", 5.0)] },
        Preset { name: "Parlour upright", values: &[("model", 1.0), ("detune", 3.0), ("knock", 5.0), ("width", 3.0), ("room", 2.0)] },
        Preset { name: "Saloon tack", values: &[("model", 1.0), ("hard", 9.5), ("tone", 7.5), ("detune", 14.0), ("knock", 5.0), ("width", 3.0), ("decay", 3.5), ("room", 3.0)] },
        Preset { name: "Felt at night", values: &[("model", 2.0), ("hard", 2.5), ("knock", 7.0), ("width", 4.0), ("room", 5.0), ("detune", 1.5)] },
        Preset { name: "Valve console mono", values: &[("model", 1.0), ("hard", 6.5), ("drive", 6.0), ("width", 0.0), ("room", 1.0), ("dynamics", 4.0)] },
        Preset { name: "Tack upright", values: &[("model", 3.0), ("room", 6.0), ("decay", 7.0), ("knock", 2.0)] },
        Preset { name: "Recital hall", values: &[("model", 4.0), ("mic", 1.0), ("mic_place", 3.0), ("mic_distance", 5.0), ("room", 3.5)] },
        Preset { name: "Close pop grand", values: &[("model", 4.0), ("mic", 1.0), ("mic_place", 1.0), ("dynamics", 4.5)] },
        Preset { name: "Home upright", values: &[("model", 5.0), ("mic_place", 2.0), ("mic_distance", 1.0)] },
        Preset { name: "Old radio upright", values: &[("model", 5.0), ("mic", 4.0), ("mic_distance", 2.0), ("drive", 3.0)] },
        Preset { name: "Ribbon ballad", values: &[("mic", 2.0), ("mic_place", 2.0), ("mic_distance", 2.0), ("hard", 4.0), ("room", 3.0)] },
    ],
};

const KEYS: usize = 88;
const SPEEDS: [f64; 6] = [0.35, 0.8, 1.6, 2.8, 4.5, 7.0];
const PARTIALS: usize = 56;
const VOICES: usize = 40;
/// How loud the tacks tick against the strings.
const TICK: f32 = 0.03;

struct Key {
    hz: f32,
    b: f32,
    n: usize,
    /// Displacement amplitude and phase of each partial, per hammer speed.
    amp: Vec<[[f32; PARTIALS]; 6]>,
    phase: [f32; PARTIALS],
    level: f32,
}

/// Straight lines between the three published strings, in log space.
fn between(midi: f64, c2: f64, c4: f64, c7: f64) -> f64 {
    let (a, b, t) = if midi < 60.0 { (c2, c4, (midi - 36.0) / 24.0) } else { (c4, c7, (midi - 60.0) / 36.0) };
    (a.ln() + (b.ln() - a.ln()) * t).exp()
}

fn inharmonicity(midi: f64) -> f64 {
    (0.0926 * midi - 13.64).exp() + (-0.0847 * midi - 5.82).exp()
}

fn simulate(midi: f64, hz: f64, b: f64, n: usize, speed: f64) -> [(f64, f64); PARTIALS] {
    let string_mass = between(midi, 35.0e-3, 3.93e-3, 0.467e-3);
    let hammer_mass = between(midi, 4.9e-3, 2.97e-3, 2.2e-3);
    let stiffness = between(midi, 4.0e8, 4.5e9, 1.0e12);
    let power = between(midi, 2.3, 2.5, 3.0);
    let strike = if midi < 60.0 { 0.12 } else { 0.12 - (midi - 60.0) * 0.0011 };
    let dt = 1.0 / 400_000.0;
    let mut q = [0.0f64; PARTIALS];
    let mut v = [0.0f64; PARTIALS];
    let mut shape = [0.0f64; PARTIALS];
    let mut w2 = [0.0f64; PARTIALS];
    for i in 0..n {
        let p = (i + 1) as f64;
        shape[i] = (p * std::f64::consts::PI * strike).sin();
        let w = std::f64::consts::TAU * hz * p * ((1.0 + b * p * p) / (1.0 + b)).sqrt();
        w2[i] = w * w;
    }
    let (mut h, mut hv) = (0.0f64, speed);
    let push = 2.0 * dt / string_mass;
    let mut touched = false;
    for step in 0..(0.007 / dt) as usize {
        let mut y = 0.0;
        for i in 0..n {
            y += q[i] * shape[i];
        }
        let squeeze = h - y;
        let force = if squeeze > 0.0 {
            touched = true;
            stiffness * squeeze.powf(power)
        } else {
            if touched && hv < 0.0 && step > 200 && squeeze < -2.0e-4 {
                break;
            }
            0.0
        };
        hv -= force / hammer_mass * dt;
        h += hv * dt;
        let f = force * push;
        for i in 0..n {
            v[i] += f * shape[i] - w2[i] * q[i] * dt;
            q[i] += v[i] * dt;
        }
    }
    let mut out = [(0.0, 0.0); PARTIALS];
    for i in 0..n {
        let u = v[i] / w2[i].sqrt();
        out[i] = ((q[i] * q[i] + u * u).sqrt(), q[i].atan2(u));
    }
    out
}

/// How well the soundboard turns string force into sound, by frequency.
fn board(hz: f32, model: usize) -> f32 {
    let (low, high, slope) = match model {
        0 => (75.0, 2300.0, 1.1),
        1 => (125.0, 2500.0, 1.1),
        _ => (110.0, 1000.0, 1.5),
    };
    let x = hz / low;
    let bass = x * x / (1.0 + x * x);
    let treble = 1.0 / (1.0 + (hz / high).powf(slope * 2.0)).sqrt();
    // Broad peaks and dips, different for each piano.
    let o = hz.log2() * (1.0 + 0.07 * model as f32);
    let bumps = 1.3 * (o * 7.1).sin() + 1.1 * (o * 12.7 + 1.0).sin() + 0.9 * (o * 21.3 + 2.0).sin();
    bass * treble * db(bumps * if model == 0 { 0.9 } else { 1.5 })
}

fn keys() -> &'static [Key] {
    static TABLE: OnceLock<Vec<Key>> = OnceLock::new();
    TABLE.get_or_init(|| {
        // Stretch the octaves so second partials meet, as a tuner would.
        let mut hz = [0.0f64; KEYS];
        for (i, h) in hz.iter_mut().enumerate() {
            let m = i as f64 + 21.0;
            let mut c = 0.0;
            let (mut at, up) = (69.0f64, m >= 69.0);
            while (at - m).abs() > 0.5 {
                let next = if up { at + 1.0 } else { at - 1.0 };
                let (lo, hi) = (next.min(at), next.max(at));
                let gap = ((1.0 + 4.0 * inharmonicity(lo)) / (1.0 + inharmonicity(lo + 12.0))).log2() * 1200.0 / 24.0;
                c += if up { gap.max(0.0) } else { -gap.max(0.0) } * if hi > 96.0 { 0.6 } else { 1.0 };
                at = next;
            }
            *h = 440.0 * ((m - 69.0) / 12.0 + c / 1200.0).exp2();
        }
        let build = |i: usize| {
            let m = i as f64 + 21.0;
            let b = inharmonicity(m).min(0.016);
            let mut n = 0;
            while n < PARTIALS {
                let p = (n + 1) as f64;
                if hz[i] * p * (1.0 + b * p * p).sqrt() > 12_000.0 {
                    break;
                }
                n += 1;
            }
            let n = n.max(1);
            let mut amp = vec![[[0.0; PARTIALS]; 6]];
            let mut phase = [0.0; PARTIALS];
            for (s, &speed) in SPEEDS.iter().enumerate() {
                let r = simulate(m, hz[i], b, n, speed);
                for k in 0..n {
                    // Force on the bridge grows with partial number.
                    amp[0][s][k] = (r[k].0 * (k + 1) as f64) as f32;
                    if s == 3 {
                        phase[k] = r[k].1 as f32 + if k % 2 == 1 { std::f32::consts::PI } else { 0.0 };
                    }
                }
            }
            let mut key = Key { hz: hz[i] as f32, b: b as f32, n, amp, phase, level: 1.0 };
            let power: f32 = (0..n)
                .map(|k| {
                    let f = key.partial(k);
                    (key.amp[0][3][k] * board(f, 0)).powi(2)
                })
                .sum();
            // Even out the keys, then tilt gently towards the bass.
            key.level = 0.17 / power.sqrt() * db((60.0 - m as f32) * 0.05 - (m as f32 - 84.0).max(0.0) * 0.12);
            key
        };
        let threads = 4;
        let mut all: Vec<Option<Key>> = (0..KEYS).map(|_| None).collect();
        std::thread::scope(|s| {
            for (t, part) in all.chunks_mut(KEYS.div_ceil(threads)).enumerate() {
                let build = &build;
                s.spawn(move || {
                    for (j, slot) in part.iter_mut().enumerate() {
                        *slot = Some(build(t * KEYS.div_ceil(threads) + j));
                    }
                });
            }
        });
        all.into_iter().flatten().collect()
    })
}

impl Key {
    fn partial(&self, k: usize) -> f32 {
        let p = (k + 1) as f32;
        self.hz * p * ((1.0 + self.b * p * p) / (1.0 + self.b)).sqrt()
    }
}

#[derive(Clone)]
struct Voice {
    bank: Bank,
    ring: Ring,
    /// Sounding through `ring`, not `bank`.
    real: bool,
    note: u8,
    held: bool,
    ringing: bool,
    age: u64,
    ramp: f32,
    ramp_step: f32,
    fade: bool,
}

pub struct Grand {
    sr: f32,
    p: [f32; SPECS.len()],
    keys: &'static [Key],
    real: [Option<&'static Piano>; 6],
    voices: Vec<Voice>,
    clock: u64,
    pedal: bool,
    board: Bank,
    noise: f32,
    noise_step: f32,
    noise_lp: OnePole,
    click: f32,
    click_step: f32,
    click_hp: [OnePole; 2],
    symp: Sympathy,
    tone: [OnePole; 2],
    drive: [Drive; 2],
    mics: Mics,
    room: Room,
    width: Smooth,
    vol: Smooth,
    expression: f32,
    rng: Rng,
}

impl Grand {
    /// For voicing a measured piano against a recording.
    pub fn replace(&mut self, model: usize, piano: &'static Piano) {
        self.real[model] = Some(piano);
    }

    /// A key of a measured piano.
    fn strike_real(&mut self, piano: &Piano, note: u8, v: f32, extra: f32) {
        let p = self.p;
        let model = p[MODEL] as usize;
        let tack = model == 3;
        let speed = ((v - 0.7) * 3.2).exp();
        let (soft, loud) = if tack { (0.3, 0.73) } else { (0.28, 0.8) };
        let blow = Blow {
            note,
            hz: self.keys[(note - 21) as usize].hz * cents(p[TUNE]),
            force: (v + (p[HARD] - 5.0) * 0.06 - soft) / (loud - soft),
            gain: speed * db(extra - 2.0 * speed.ln().max(0.0)),
            sustain: ((p[DECAY] - 5.0) * 0.28).exp2(),
            detune: (p[DETUNE] - 0.6).max(0.0),
            noise: p[KNOCK] / 3.0 * self.mics.hammers,
            pan: self.mics.pan(note, false),
        };
        let sr = self.sr;
        let slot = self.slot(note);
        self.clock += 1;
        let voice = &mut self.voices[slot];
        voice.ring.strike(piano, &blow, sr);
        voice.real = true;
        voice.note = note;
        voice.held = true;
        voice.ringing = true;
        voice.fade = false;
        voice.age = self.clock;
        voice.ramp = 1.0;
        if tack {
            self.click = self.click.max(TICK * blow.noise * speed.powf(1.2));
        }
    }

    fn strike(&mut self, note: u8, vel: f32) {
        let key = &self.keys[(note - 21) as usize];
        let p = self.p;
        let model = p[MODEL] as usize;
        // Six is the natural range; below that the touch gets more even.
        let range = p[DYN] / 6.0;
        let v = 0.62 + (vel - 0.62) * range.min(1.0);
        let extra = (range.max(1.0) - 1.0) * (vel - 0.62) * 24.0;
        if let Some(piano) = self.real[model] {
            return self.strike_real(piano, note, v, extra);
        }
        let speed = (0.29 * (v * 3.2).exp()).min(6.9);
        // Harder felt sounds like a faster hammer; the level is put back after.
        let hard = (p[HARD] - 5.0) * 0.2 + [0.0, 0.1, -0.75, 0.0, 0.0, 0.0][model];
        let heard = (speed * hard.exp()).clamp(0.36, 6.9);
        let hi = SPEEDS.iter().position(|&s| s as f32 >= heard).unwrap_or(5).max(1);
        let (a, b) = (SPEEDS[hi - 1] as f32, SPEEDS[hi] as f32);
        let t = (heard / a).ln() / (b / a).ln();
        let gain = key.level * speed / heard * db(extra - 2.0 * (speed / 2.8).ln().max(0.0));

        let sustain = (( p[DECAY] - 5.0) * 0.28).exp2() * [1.0, 0.62, 0.55, 1.0, 1.0, 1.0][model];
        let m = note as f32;
        let slow = 1700.0f32;
        let bend = |f: f32| 1.0 + (f / slow).powf(1.3);
        let base = 12.0 * (-(m - 33.0).max(-6.0) / 18.0).exp2() * sustain * bend(key.hz);
        let detune = p[DETUNE];
        let second = 0.2 + 0.3 * (detune / 10.0).min(1.0);
        let tune = cents(p[TUNE]);
        let pan = ((m - 60.0) / 48.0).clamp(-1.0, 1.0) * 0.35;
        let spread = cents(detune * if note < 33 { 0.15 } else { 0.5 });

        let place = self.mics.pan(note, true);
        let slot = self.slot(note);
        let voice = &mut self.voices[slot];
        voice.bank.clear();
        voice.real = false;
        for k in 0..key.n.min(MAX_MODES / 2) {
            let f = key.partial(k) * tune;
            let amps = &key.amp[0];
            let (x, y) = (amps[hi - 1][k].max(1e-12), amps[hi][k].max(1e-12));
            let amp = (x.ln() + (y.ln() - x.ln()) * t).exp() * gain * board(f, model);
            // Every partial reaches the two microphones a little differently.
            let scatter = ((note as f32 * 12.99 + k as f32 * 78.23).sin() * 43_758.547).fract() * 0.5;
            let side = (pan + scatter).clamp(-0.8, 0.8);
            let (l, r) = ((0.5 * (1.0 - side)).sqrt(), (0.5 * (1.0 + side)).sqrt());
            let ends = [[l * place[0], r * place[1]], [r * place[0], l * place[1]]];
            let fast = base / bend(f);
            let mode = Mode { hz: f / spread, amp: amp * (1.0 - second), phase: key.phase[k], t60: fast, left: ends[0][0], right: ends[0][1] };
            voice.bank.push(mode, self.sr);
            let beat = spread * (1.0 + 0.000_12 * ((k as f32 * 1.7 + note as f32).sin()));
            voice.bank.push(Mode { hz: f * beat, amp: amp * second, t60: fast * 3.3, left: ends[1][0], right: ends[1][1], ..mode }, self.sr);
        }
        self.clock += 1;
        voice.note = note;
        voice.held = true;
        voice.ringing = true;
        voice.fade = false;
        voice.age = self.clock;
        voice.ramp = 0.0;
        voice.ramp_step = 1.0 / (self.sr * (0.0016 * (-(m - 60.0) / 30.0).exp2()).clamp(0.0005, 0.004));

        let knock = p[KNOCK] * 0.1 * self.mics.hammers * (speed / 2.8).powf(0.8);
        let rng = &mut self.rng;
        let jitter: [f32; 4] = std::array::from_fn(|_| rng.bi());
        let treble = ((m - 50.0) / 50.0).clamp(0.0, 1.0);
        self.board.excite(|i| {
            let tilt = if i < 12 { 1.0 - 0.6 * treble } else { 0.35 + 0.8 * treble };
            knock * 0.016 * tilt * (1.0 + 0.4 * jitter[i % 4]) * if i % 2 == 0 { 1.0 } else { -1.0 }
        });
        self.noise = self.noise.max(knock * 0.05);
    }

    /// The same key again, else a free voice, else the oldest released one.
    fn slot(&mut self, note: u8) -> usize {
        for v in self.voices.iter_mut().filter(|v| v.ringing && v.note == note && !v.fade) {
            v.fade = true;
            v.held = false;
        }
        if let Some(i) = self.voices.iter().position(|v| !v.ringing) {
            return i;
        }
        let pick = |v: &Voice| (v.held, !v.fade, v.age);
        (0..self.voices.len()).min_by_key(|&i| pick(&self.voices[i])).unwrap_or(0)
    }

    fn damp(&mut self, note: u8) {
        // The top strings of a piano have no dampers.
        if note >= 90 {
            return;
        }
        let sr = self.sr;
        let t = 0.32 * (-(note as f32 - 40.0) / 40.0).exp2();
        for v in self.voices.iter_mut().filter(|v| v.ringing && v.note == note && !v.held && !v.fade) {
            if v.real {
                v.ring.damp(sr, |hz| t / (1.0 + hz / 6000.0));
            } else {
                v.bank.retune(1.0, sr, |hz, _| t / (1.0 + hz / 6000.0));
            }
        }
        let k = self.p[KNOCK] * 0.00022;
        self.board.excite(|i| if i < 10 { k } else { k * 0.3 });
    }
}

impl Engine for Grand {
    const INFO: &'static Info = &INFO;

    fn new(sr: f32) -> Self {
        let mut board = Bank::default();
        let mut rng = Rng::new(7);
        for i in 0..48 {
            let hz = 62.0 * (i as f32 * 0.115 + rng.uni() * 0.08).exp2();
            board.push(Mode { hz, amp: 0.0, phase: 0.0, t60: 0.26 / (1.0 + hz / 700.0) + 0.03, left: 0.7 + 0.3 * rng.bi(), right: 0.7 + 0.3 * rng.bi() }, sr);
        }
        let voice = Voice { bank: Bank::default(), ring: Ring::default(), real: false, note: 0, held: false, ringing: false, age: 0, ramp: 1.0, ramp_step: 0.0, fade: false };
        Grand {
            sr,
            p: std::array::from_fn(|i| SPECS[i].default),
            keys: keys(),
            real: [Some(measured::grand()), None, None, Some(measured::tack()), Some(measured::recital()), Some(measured::home())],
            voices: vec![voice; VOICES],
            clock: 0,
            pedal: false,
            board,
            noise: 0.0,
            noise_step: t60(0.03, sr),
            noise_lp: OnePole::new(2600.0, sr),
            click: 0.0,
            click_step: t60(0.03, sr),
            click_hp: [OnePole::new(5000.0, sr); 2],
            symp: Sympathy::new(sr),
            tone: [OnePole::new(1100.0, sr); 2],
            drive: [Drive::new(sr), Drive::new(sr)],
            mics: Mics::new(sr),
            room: Room::new(sr, 1.1),
            width: Smooth::new(0.6, 0.03, sr),
            vol: Smooth::new(0.0, 0.03, sr),
            expression: 1.0,
            rng,
        }
    }

    fn set_params(&mut self, v: &[f32]) {
        self.p.copy_from_slice(v);
        self.width.set(v[WIDTH] / 6.0);
        self.vol.set(volume(v[VOL]) * self.expression);
        self.mics.set(v[MIC] as usize, v[PLACE] as usize, v[FAR]);
        self.room.set((v[ROOM] + self.mics.room).min(10.0));
        self.drive.iter_mut().for_each(|d| d.set(v[DRIVE]));
    }

    fn note_on(&mut self, note: u8, vel: f32) {
        if (21..=108).contains(&note) {
            self.strike(note, vel.clamp(0.01, 1.0));
        }
    }

    fn note_off(&mut self, note: u8) {
        let mut any = false;
        for v in self.voices.iter_mut().filter(|v| v.note == note && v.held) {
            v.held = false;
            any = true;
        }
        if any && !self.pedal {
            self.damp(note);
        }
    }

    fn control(&mut self, c: Control) {
        match c {
            Control::Pedal(down) => {
                let lifted = self.pedal && !down;
                self.pedal = down;
                if lifted {
                    for i in 0..VOICES {
                        if self.voices[i].ringing && !self.voices[i].held {
                            self.damp(self.voices[i].note);
                        }
                    }
                }
            }
            Control::Expression(x) => self.expression = x,
            Control::AllOff => {
                self.pedal = false;
                for i in 0..VOICES {
                    let n = self.voices[i].note;
                    self.note_off(n);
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
        let (mut wl, mut wr): (Wide, Wide) = ([[0.0; 8]; BLOCK], [[0.0; 8]; BLOCK]);
        let (mut al, mut ar) = ([0.0f32; BLOCK], [0.0f32; BLOCK]);
        for v in self.voices.iter_mut().filter(|v| v.ringing) {
            if v.real {
                let (mut ol, mut or) = ([0.0f32; BLOCK], [0.0f32; BLOCK]);
                v.ring.render(&mut ol[..len], &mut or[..len]);
                for i in 0..len {
                    if v.fade {
                        v.ramp = (v.ramp - 1.0 / (0.012 * self.sr)).max(0.0);
                    }
                    al[i] += ol[i] * v.ramp;
                    ar[i] += or[i] * v.ramp;
                }
                if v.fade && v.ramp <= 0.0 {
                    v.ringing = false;
                }
            } else if v.ramp >= 1.0 && !v.fade {
                v.bank.render(&mut wl, &mut wr, len);
            } else {
                // Starting or being replaced: give it its own fade.
                let (mut ol, mut or): (Wide, Wide) = ([[0.0; 8]; BLOCK], [[0.0; 8]; BLOCK]);
                v.bank.render(&mut ol, &mut or, len);
                let step = if v.fade { -1.0 / (0.006 * self.sr) } else { v.ramp_step };
                for i in 0..len {
                    v.ramp = (v.ramp + step).clamp(0.0, 1.0);
                    let g = v.ramp * v.ramp * (3.0 - 2.0 * v.ramp);
                    al[i] += ol[i].iter().sum::<f32>() * g;
                    ar[i] += or[i].iter().sum::<f32>() * g;
                }
                if v.fade && v.ramp <= 0.0 {
                    v.ringing = false;
                }
            }
            if if v.real { v.ring.is_empty() } else { v.bank.is_empty() } {
                v.ringing = false;
            }
        }
        self.board.render(&mut wl, &mut wr, len);
        collapse(&wl, left);
        collapse(&wr, right);
        let mut mono = [0.0f32; BLOCK];
        for i in 0..len {
            self.noise *= self.noise_step;
            let n = self.noise_lp.lp(self.rng.bi()) * self.noise;
            left[i] += al[i] + n;
            right[i] += ar[i] + n * 0.8;
            if self.click > 1e-6 {
                self.click *= self.click_step;
                left[i] += self.click_hp[0].hp(self.rng.bi()) * self.click;
                right[i] += self.click_hp[1].hp(self.rng.bi()) * self.click;
            }
            mono[i] = left[i] + right[i];
        }
        self.symp.render(&mono[..len], self.pedal, self.p[SYMP] * 0.1, left, right);
        let tilt = (self.p[TONE] - 5.0) / 5.0;
        let (low, high) = (db(-tilt * 2.5), db(tilt * 8.0));
        let drive = self.p[DRIVE] > 0.01;
        for (l, r) in left.iter_mut().zip(right.iter_mut()) {
            let w = self.width.next();
            let (mid, side) = ((*l + *r) * 0.5, (*l - *r) * 0.5 * w);
            for (ch, (out, x)) in [(l, mid + side), (r, mid - side)].into_iter().enumerate() {
                let a = self.tone[ch].lp(x);
                let y = a * low + (x - a) * high;
                *out = if drive { self.drive[ch].run(y) } else { y };
            }
        }
        self.room.run(left, right);
        self.mics.run(left, right);
        for (l, r) in left.iter_mut().zip(right.iter_mut()) {
            let g = self.vol.next();
            *l *= g;
            *r *= g;
        }
    }
}
