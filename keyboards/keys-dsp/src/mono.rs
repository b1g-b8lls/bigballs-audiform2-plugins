//! A three-oscillator monophonic synthesizer with a four-stage ladder filter.
//!
//! Low-note priority and single triggering as on the 1970 original: a new
//! attack needs every key up first, and the lowest key held wins.

use crate::common::*;
use crate::fx::{Delay, Room};
use crate::spec::*;
use crate::{Control, Engine};
use std::f32::consts::PI;

const RANGES: &[&str] = &["Lo", "32'", "16'", "8'", "4'", "2'"];
const WAVES: &[&str] = &["Triangle", "Shark", "Saw", "Square", "Wide", "Narrow"];
const WAVES3: &[&str] = &["Triangle", "Ramp", "Saw", "Square", "Wide", "Narrow"];

specs! {
    TUNE = knob("tune", "Tune", -250.0, 250.0, 1.0, " ct", 0.0);
    GLIDE = dial("glide", "Glide", 0.0);
    MODMIX = dial("mod_mix", "Mod mix", 0.0);
    OSCMOD = switch("osc_mod", "Osc mod", true);
    FILMOD = switch("filter_mod", "Filter mod", false);
    R1 = choice("range1", "Range 1", RANGES, 2);
    W1 = choice("wave1", "Wave 1", WAVES, 2);
    R2 = choice("range2", "Range 2", RANGES, 2);
    W2 = choice("wave2", "Wave 2", WAVES, 2);
    T2 = knob("tune2", "Detune 2", -8.0, 8.0, 1.0, " st", 0.06);
    R3 = choice("range3", "Range 3", RANGES, 1);
    W3 = choice("wave3", "Wave 3", WAVES3, 3);
    T3 = knob("tune3", "Detune 3", -8.0, 8.0, 1.0, " st", -0.05);
    KEY3 = switch("osc3_keys", "Osc 3 keys", true);
    L1 = dial("level1", "Osc 1", 7.0);
    L2 = dial("level2", "Osc 2", 7.0);
    L3 = dial("level3", "Osc 3", 5.0);
    NOISE = dial("noise", "Noise", 0.0);
    PINK = switch("pink", "Pink", false);
    FEED = dial("feedback", "Feedback", 0.0);
    CUT = knob("cutoff", "Cutoff", 20.0, 18_000.0, 0.25, " Hz", 420.0);
    EMPH = dial("emphasis", "Emphasis", 3.0);
    AMOUNT = dial("contour", "Contour", 6.0);
    KB1 = switch("key_follow1", "Keys 1/3", true);
    KB2 = switch("key_follow2", "Keys 2/3", false);
    FA = knob("f_attack", "Filter: Attack", 1.0, 10_000.0, 0.2, " ms", 4.0);
    FD = knob("f_decay", "Filter: Decay", 4.0, 20_000.0, 0.2, " ms", 600.0);
    FS = dial("f_sustain", "Filter: Sustain", 2.5);
    AA = knob("a_attack", "Loudness: Attack", 1.0, 10_000.0, 0.2, " ms", 2.0);
    AD = knob("a_decay", "Loudness: Decay", 4.0, 20_000.0, 0.2, " ms", 900.0);
    AS = dial("a_sustain", "Loudness: Sustain", 7.0);
    REL = switch("decay_on", "Loudness: Decay on", false);
    ROOM = dial("room", "Room", 0.0);
    VOL = dial("volume", "Volume", 7.0);
    // The mixing desk after the synth. All neutral by default. New ones go at the end.
    LOW = knob("low_cut", "Low cut", 20.0, 200.0, 0.5, " Hz", 20.0);
    TONE = dial_around("tone", "Tone");
    WIDTH = dial("width", "Width", 0.0);
    BASS = dial_around("bass", "Bass");
}

static INFO: Info = Info {
    name: "Vintage Ladder Mono",
    low: 41,
    high: 84,
    params: SPECS,
    presets: &[
        Preset { name: "Fat bass", values: &[] },
        Preset { name: "Rubber funk bass", values: &[("range3", 2.0), ("level3", 0.0), ("cutoff", 180.0), ("emphasis", 6.0), ("contour", 7.5), ("f_decay", 260.0), ("f_sustain", 0.5), ("a_sustain", 6.0)] },
        Preset { name: "Soaring lead", values: &[("range1", 3.0), ("range2", 3.0), ("range3", 2.0), ("wave3", 2.0), ("cutoff", 1500.0), ("emphasis", 3.5), ("contour", 5.0), ("f_attack", 20.0), ("f_decay", 1500.0), ("f_sustain", 6.0), ("a_sustain", 9.0), ("glide", 3.5), ("decay_on", 1.0), ("a_decay", 350.0), ("key_follow2", 1.0), ("room", 4.0)] },
        Preset { name: "Whistling sine", values: &[("level1", 0.0), ("level2", 0.0), ("level3", 0.0), ("noise", 0.4), ("cutoff", 523.0), ("emphasis", 10.0), ("contour", 0.0), ("key_follow2", 1.0), ("a_attack", 30.0), ("a_sustain", 10.0), ("glide", 3.0), ("room", 5.0)] },
        Preset { name: "Square flute", values: &[("range1", 3.0), ("wave1", 3.0), ("level2", 0.0), ("range3", 0.0), ("wave3", 0.0), ("osc3_keys", 0.0), ("level3", 0.0), ("tune3", 1.0), ("cutoff", 700.0), ("emphasis", 1.0), ("contour", 2.5), ("f_attack", 45.0), ("a_attack", 35.0), ("a_sustain", 9.0), ("noise", 0.8), ("room", 3.5)] },
        Preset { name: "Brass stab", values: &[("range1", 2.0), ("range2", 3.0), ("level3", 0.0), ("cutoff", 350.0), ("emphasis", 1.5), ("contour", 7.0), ("f_attack", 60.0), ("f_decay", 700.0), ("f_sustain", 5.5), ("a_attack", 12.0), ("a_sustain", 8.5), ("room", 2.5)] },
        Preset { name: "Overloaded feedback lead", values: &[("range1", 3.0), ("range2", 3.0), ("tune2", 7.0), ("level3", 0.0), ("level1", 9.0), ("level2", 8.0), ("feedback", 8.0), ("cutoff", 1100.0), ("emphasis", 5.0), ("contour", 4.5), ("f_sustain", 5.0), ("glide", 2.0), ("a_sustain", 9.0), ("room", 3.0)] },
        Preset { name: "Wind", values: &[("level1", 0.0), ("level2", 0.0), ("level3", 0.0), ("noise", 8.0), ("pink", 1.0), ("cutoff", 500.0), ("emphasis", 7.5), ("contour", 3.0), ("f_attack", 2500.0), ("f_decay", 4000.0), ("a_attack", 900.0), ("a_sustain", 10.0), ("decay_on", 1.0), ("a_decay", 3000.0), ("room", 5.0)] },
        // Fitted to recordings. All three want short notes, with the release filling the gaps.
        Preset { name: "Wide octave bass", values: &[("tune", -3.5), ("range1", 1.0), ("range2", 2.0), ("tune2", 0.185), ("level1", 9.8), ("level2", 5.2), ("level3", 0.0), ("noise", 0.4), ("feedback", 7.7), ("cutoff", 4740.0), ("emphasis", 1.6), ("contour", 9.1), ("f_attack", 420.0), ("f_decay", 172.0), ("f_sustain", 6.7), ("a_attack", 794.0), ("a_decay", 1640.0), ("a_sustain", 4.9), ("decay_on", 1.0), ("low_cut", 80.0), ("tone", -5.2), ("width", 9.5), ("volume", 6.0)] },
        Preset { name: "Snappy pulse bass", values: &[("tune", 53.0), ("range1", 1.0), ("wave1", 3.0), ("range2", 1.0), ("wave2", 4.0), ("tune2", -0.27), ("range3", 1.0), ("wave3", 3.0), ("tune3", 0.0), ("level1", 9.5), ("level2", 8.0), ("level3", 0.0), ("noise", 0.3), ("feedback", 6.4), ("cutoff", 1480.0), ("emphasis", 0.1), ("contour", 10.0), ("key_follow1", 0.0), ("key_follow2", 1.0), ("f_attack", 78.5), ("f_decay", 215.0), ("f_sustain", 3.5), ("a_attack", 3.93), ("a_decay", 286.0), ("a_sustain", 3.6), ("decay_on", 1.0), ("low_cut", 37.0), ("tone", 1.1), ("bass", -2.6), ("width", 5.0), ("volume", 6.0)] },
        Preset { name: "Deep stacked bass", values: &[("tune", 18.0), ("range1", 1.0), ("wave1", 3.0), ("range2", 2.0), ("wave2", 2.0), ("tune2", -0.08), ("range3", 2.0), ("wave3", 3.0), ("tune3", 0.12), ("level1", 6.6), ("level2", 7.0), ("level3", 6.4), ("noise", 0.9), ("feedback", 1.1), ("cutoff", 7980.0), ("emphasis", 1.7), ("contour", 6.0), ("key_follow1", 1.0), ("key_follow2", 0.0), ("f_attack", 2.52), ("f_decay", 200.0), ("f_sustain", 5.8), ("a_attack", 1.38), ("a_decay", 371.0), ("a_sustain", 3.4), ("decay_on", 1.0), ("low_cut", 50.0), ("tone", -1.0), ("bass", 6.9), ("width", 0.5), ("volume", 6.0)] },
    ],
};

/// The middle of the bass knob's slope, in Hz.
const DEEP: f32 = 150.0;
/// Where the tone knob pivots, in Hz.
const TILT: f32 = 1250.0;

/// Rounds off a step so it does not alias.
#[inline]
fn blep(t: f32, dt: f32) -> f32 {
    if t < dt {
        let x = t / dt;
        x + x - x * x - 1.0
    } else if t > 1.0 - dt {
        let x = (t - 1.0) / dt;
        x * x + x + x + 1.0
    } else {
        0.0
    }
}

#[derive(Clone)]
struct Osc {
    phase: f32,
    drift: f32,
    aim: f32,
    tri: f32,
}

impl Osc {
    #[inline]
    fn run(&mut self, hz: f32, wave: usize, third: bool, sr: f32) -> f32 {
        let dt = (hz / sr).clamp(1e-7, 0.45);
        self.phase += dt;
        if self.phase >= 1.0 {
            self.phase -= 1.0;
        }
        let p = self.phase;
        let saw = 2.0 * p - 1.0 - blep(p, dt);
        let pulse = |w: f32| {
            let q = (p + 1.0 - w).fract();
            (if p < w { 1.0 } else { -1.0 }) + blep(p, dt) - blep(q, dt) - (2.0 * w - 1.0)
        };
        // A triangle only has corners, and those alias far less than steps.
        let tri = 1.0 - 4.0 * (p - 0.5).abs();
        self.tri = tri;
        match wave {
            0 => tri,
            1 if third => -saw,
            1 => 0.55 * tri + 0.45 * saw,
            2 => saw,
            3 => pulse(0.48) * 0.8,
            4 => pulse(0.29) * 0.8,
            _ => pulse(0.17) * 0.8,
        }
    }
}

/// Attack, decay and sustain; release reuses the decay knob or is short.
#[derive(Clone, Default)]
struct Contour {
    y: f32,
    rising: bool,
}

impl Contour {
    #[inline]
    fn run(&mut self, gate: bool, a: f32, d: f32, s: f32, rel: f32) -> f32 {
        if !gate {
            self.rising = false;
            self.y -= self.y * rel;
        } else if self.rising {
            // A capacitor charging towards more than full, cut off at full.
            self.y += (1.25 - self.y) * a;
            if self.y >= 1.0 {
                self.y = 1.0;
                self.rising = false;
            }
        } else {
            self.y += (s - self.y) * d;
        }
        self.y + TINY
    }
}

pub struct Mono {
    sr: f32,
    p: [f32; SPECS.len()],
    held: [bool; 128],
    gate: bool,
    pitch: f32,
    target: f32,
    osc: [Osc; 3],
    s: [f32; 4],
    level: [Smooth; 6],
    fenv: Contour,
    aenv: Contour,
    cut: Smooth,
    emph: Smooth,
    wheel: Smooth,
    bend: Smooth,
    last3: f32,
    last: f32,
    pink: [f32; 3],
    red: f32,
    os: Twice,
    dc: OnePole,
    room: Room,
    vol: Smooth,
    expression: f32,
    tick: u32,
    rng: Rng,
    desk: Desk,
}

/// What a mixing desk would do to the finished sound: cut the lowest lows, tilt
/// the tone, and spread everything above the bass between the speakers.
struct Desk {
    sr: f32,
    low: Svf,
    low_on: Smooth,
    bass: OnePole,
    bass_gain: Smooth,
    bass_knob: f32,
    shelf: OnePole,
    shelf_gain: Smooth,
    tone: f32,
    under: [OnePole; 2],
    line: Delay,
    lfo: [f32; 2],
    width: Smooth,
}

impl Desk {
    fn new(sr: f32) -> Self {
        Desk {
            sr,
            low: Svf::new(20.0, 0.707, sr),
            low_on: Smooth::new(0.0, 0.02, sr),
            bass: OnePole::new(DEEP, sr),
            bass_gain: Smooth::new(0.0, 0.02, sr),
            bass_knob: 0.0,
            shelf: OnePole::new(1200.0, sr),
            shelf_gain: Smooth::new(1.0, 0.02, sr),
            tone: 0.0,
            under: [OnePole::new(160.0, sr); 2],
            line: Delay::new((0.05 * sr) as usize),
            lfo: [0.0, 0.3],
            width: Smooth::new(0.0, 0.03, sr),
        }
    }

    fn set(&mut self, low: f32, tone: f32, width: f32, bass: f32) {
        self.low.set(low, 0.707, self.sr);
        self.low_on.set(if low > 20.5 { 1.0 } else { 0.0 });
        let g = 10f32.powf(tone * 1.8 / 20.0);
        if tone != self.tone {
            self.tone = tone;
            self.shelf.set(TILT * g.sqrt(), self.sr);
        }
        self.shelf_gain.set(g);
        let g = 10f32.powf(bass * 1.5 / 20.0);
        if bass != self.bass_knob {
            self.bass_knob = bass;
            self.bass.set(DEEP / g.sqrt(), self.sr);
        }
        self.bass_gain.set(g - 1.0);
        self.width.set(width * 0.1);
    }

    #[inline]
    fn run(&mut self, x: f32) -> (f32, f32) {
        let cut = self.low.run(x).2;
        let x = x + (cut - x) * self.low_on.next();
        let x = x + self.bass.lp(x) * self.bass_gain.next();
        let under = self.shelf.lp(x);
        let x = under + (x - under) * self.shelf_gain.next();
        // Two slowly moving echoes, added on one side and taken off on the other, so
        // that both speakers together still give the plain sound.
        let high = self.under[0].hp(x);
        let high = self.under[1].hp(high);
        self.line.push(high);
        for (p, hz) in self.lfo.iter_mut().zip([0.31, 0.47]) {
            *p += hz / self.sr;
            *p -= p.floor();
        }
        let wave = |p: f32| 1.0 - 4.0 * (p - 0.5).abs();
        let a = self.line.tap((0.0305 + 0.0012 * wave(self.lfo[0])) * self.sr);
        let b = self.line.tap((0.0137 + 0.0009 * wave(self.lfo[1])) * self.sr);
        let side = (a - b) * 0.7 * self.width.next();
        (x + side, x - side)
    }
}

impl Mono {
    fn pick(&mut self) {
        match self.held.iter().position(|h| *h) {
            Some(n) => {
                self.target = n as f32;
                if !self.gate {
                    self.gate = true;
                    self.fenv.rising = true;
                    self.aenv.rising = true;
                }
            }
            None => self.gate = false,
        }
    }
}

impl Engine for Mono {
    const INFO: &'static Info = &INFO;

    fn new(sr: f32) -> Self {
        let s2 = sr * 2.0;
        let osc = |p| Osc { phase: p, drift: 0.0, aim: 0.0, tri: 0.0 };
        Mono {
            sr,
            p: std::array::from_fn(|i| SPECS[i].default),
            held: [false; 128],
            gate: false,
            pitch: 48.0,
            target: 48.0,
            osc: [osc(0.1), osc(0.43), osc(0.77)],
            s: [0.0; 4],
            level: [Smooth::new(0.0, 0.01, sr); 6],
            fenv: Contour::default(),
            aenv: Contour::default(),
            cut: Smooth::new(8.0, 0.008, sr),
            emph: Smooth::new(0.0, 0.01, sr),
            wheel: Smooth::new(0.0, 0.01, sr),
            bend: Smooth::new(0.0, 0.004, sr),
            last3: 0.0,
            last: 0.0,
            pink: [0.0; 3],
            red: 0.0,
            os: Twice::default(),
            dc: OnePole::new(8.0, s2),
            room: Room::new(sr, 1.3),
            vol: Smooth::new(0.0, 0.03, sr),
            expression: 1.0,
            tick: 0,
            rng: Rng::new(5),
            desk: Desk::new(sr),
        }
    }

    fn set_params(&mut self, v: &[f32]) {
        self.p.copy_from_slice(v);
        for (i, ix) in [L1, L2, L3, NOISE].into_iter().enumerate() {
            self.level[i].set((v[ix] * 0.1).powf(1.4));
        }
        self.level[4].set((v[FEED] * 0.1).powi(2) * 2.2);
        self.cut.set(v[CUT].log2());
        self.emph.set((v[EMPH] * 0.1).powf(0.8) * 4.25);
        self.room.set(v[ROOM]);
        self.desk.set(v[LOW], v[TONE], v[WIDTH], v[BASS]);
        self.vol.set(volume(v[VOL]) * self.expression);
    }

    fn note_on(&mut self, note: u8, _vel: f32) {
        self.held[note as usize & 127] = true;
        self.pick();
    }

    fn note_off(&mut self, note: u8) {
        self.held[note as usize & 127] = false;
        self.pick();
    }

    fn control(&mut self, c: Control) {
        match c {
            Control::Wheel(w) => self.wheel.set(w),
            Control::Bend(b) => self.bend.set(b * 2.0),
            Control::Expression(x) => self.expression = x,
            Control::AllOff => {
                self.held = [false; 128];
                self.gate = false;
            }
            Control::Pedal(_) => {}
        }
    }

    fn cut(&mut self) {
        self.control(Control::AllOff);
        self.aenv.y = 0.0;
        self.fenv.y = 0.0;
    }

    fn render(&mut self, left: &mut [f32], right: &mut [f32]) {
        let p = self.p;
        let sr2 = self.sr * 2.0;
        let secs = |ms: f32| ms * 0.001;
        // The attack reaches full at about 1.6 time constants.
        let (fa, fd) = (pole(secs(p[FA]) / 1.61, self.sr), pole(secs(p[FD]) / 3.0, self.sr));
        let (aa, ad) = (pole(secs(p[AA]) / 1.61, self.sr), pole(secs(p[AD]) / 3.0, self.sr));
        let short = pole(0.006, self.sr);
        let (frel, arel) = if p[REL] > 0.5 { (fd, ad) } else { (short, short) };
        let glide = if p[GLIDE] < 0.05 { 1.0 } else { pole(0.004 * (p[GLIDE] * 0.72).exp2(), self.sr) };
        let follow = (p[KB1] + 2.0 * p[KB2]) / 3.0;
        let waves = [p[W1] as usize, p[W2] as usize, p[W3] as usize];
        let range = |r: f32| if r < 0.5 { -7.0 } else { r - 3.0 };
        let base = [
            range(p[R1]) + p[TUNE] / 1200.0,
            range(p[R2]) + p[TUNE] / 1200.0 + p[T2] / 12.0,
            range(p[R3]) + p[TUNE] / 1200.0 + p[T3] / 12.0,
        ];
        let mix = p[MODMIX] * 0.1;
        for (l, r) in left.iter_mut().zip(right.iter_mut()) {
            self.tick = self.tick.wrapping_add(1);
            if self.tick % 2048 == 0 {
                for o in self.osc.iter_mut() {
                    o.aim = self.rng.bi() * 0.0022;
                }
            }
            self.pitch += (self.target - self.pitch) * glide;
            let white = self.rng.bi();
            self.pink[0] = 0.997 * self.pink[0] + 0.029 * white;
            self.pink[1] = 0.985 * self.pink[1] + 0.032 * white;
            self.pink[2] = 0.95 * self.pink[2] + 0.048 * white;
            let pink = (self.pink[0] + self.pink[1] + self.pink[2] + white * 0.05) * 1.6;
            self.red += (pink - self.red) * 0.02;
            let wheel = self.wheel.next();
            let modulation = (self.last3 * (1.0 - mix) + self.red * 3.0 * mix) * wheel * wheel;
            let note = (self.pitch + self.bend.next() - 69.0) / 12.0;
            let bent = if p[OSCMOD] > 0.5 { modulation * 0.6 } else { 0.0 };
            let mut hz = [0.0; 3];
            for (i, h) in hz.iter_mut().enumerate() {
                let o = &mut self.osc[i];
                o.drift += (o.aim - o.drift) * 0.000_05;
                // Free of the keyboard, oscillator 3 is a steady modulator.
                let keyed = if i == 2 && p[KEY3] < 0.5 { -0.75 } else { note + bent };
                *h = 440.0 * (keyed + base[i] + o.drift).exp2();
            }
            let fe = self.fenv.run(self.gate, fa, fd, p[FS] * 0.1, frel);
            let ae = self.aenv.run(self.gate, aa, ad, p[AS] * 0.1, arel);
            let sweep = fe * p[AMOUNT] * 0.45 + (self.pitch - 60.0) / 12.0 * follow
                + if p[FILMOD] > 0.5 { modulation * 2.5 } else { 0.0 };
            let fc = (self.cut.next() + sweep).clamp(3.5, 14.4).exp2().min(self.sr * 0.47);
            let g = (PI * fc / sr2).tan();
            let k = self.emph.next();
            let lv: [f32; 5] = std::array::from_fn(|i| self.level[i].next());
            let hiss = if p[PINK] > 0.5 { pink } else { white * 0.7 } * lv[3];
            self.os.step();
            let mut out = [0.0; 2];
            for o in out.iter_mut() {
                let a = self.osc[0].run(hz[0], waves[0], false, sr2);
                let b = self.osc[1].run(hz[1], waves[1], false, sr2);
                let c = self.osc[2].run(hz[2], waves[2], true, sr2);
                self.last3 = c;
                let x = (a * lv[0] + b * lv[1] + c * lv[2] + hiss + self.last * lv[4]) * 0.62;
                *o = self.ladder(x, g, k);
                self.last = self.dc.hp(*o);
            }
            let y = self.os.down(out) * ae * 0.62;
            let y = (y * 1.3).tanh() / 1.3 * self.vol.next();
            (*l, *r) = self.desk.run(y);
        }
        self.room.run(left, right);
    }
}

impl Mono {
    /// Four transistor pairs in a loop. The saturation of each is taken from
    /// the previous sample, which lets the loop be solved exactly.
    #[inline]
    fn ladder(&mut self, x: f32, g: f32, k: f32) -> f32 {
        let soft = |v: f32| {
            let v2 = v * v;
            // tanh(v) / v
            if v2 < 20.0 { (27.0 + v2) / (27.0 + 9.0 * v2) } else { 1.0 / v.abs() }
        };
        let s = self.s;
        let t0 = soft(x - k * s[3]);
        let t: [f32; 4] = std::array::from_fn(|i| soft(s[i]));
        // y[i] = (g * (drive of the stage before) + s[i]) / (1 + g * t[i])
        let d: [f32; 4] = std::array::from_fn(|i| 1.0 / (1.0 + g * t[i]));
        let a1 = g * t[0] * d[1];
        let a2 = g * t[1] * d[2];
        let a3 = g * t[2] * d[3];
        let b0 = g * t0 * d[0];
        let free = ((s[0] * d[0] * a1 + s[1] * d[1]) * a2 + s[2] * d[2]) * a3 + s[3] * d[3];
        let loop_gain = b0 * a1 * a2 * a3;
        let y3 = (free + loop_gain * x) / (1.0 + k * loop_gain);
        let u = x - k * y3;
        let y0 = b0 * u + s[0] * d[0];
        let y1 = a1 * y0 + s[1] * d[1];
        let y2 = a2 * y1 + s[2] * d[2];
        self.s = [2.0 * y0 - s[0], 2.0 * y1 - s[1], 2.0 * y2 - s[2], 2.0 * y3 - s[3]];
        for v in self.s.iter_mut() {
            *v = v.clamp(-8.0, 8.0) + TINY;
        }
        // Part of the lost bass comes back, as the output stage is loaded.
        y3 * (1.0 + 0.35 * k.min(4.0))
    }
}

