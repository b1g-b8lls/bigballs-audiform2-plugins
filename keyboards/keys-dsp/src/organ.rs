//! A two-motor-speed-cabinet tonewheel organ.
//!
//! All 91 wheels turn all the time from one motor, so every note shares their
//! phase and their slightly uneven gear tuning. A key closes nine contacts, one
//! per drawbar, and not quite together: that spread is the key click.

use crate::common::*;
use crate::fx::{Delay, Drive, Room};
use crate::spec::*;
use crate::{Control, Engine};

specs! {
    D16 = drawbar("d16", "16'", 8.0);
    D513 = drawbar("d5_13", "5 1/3'", 8.0);
    D8 = drawbar("d8", "8'", 8.0);
    D4 = drawbar("d4", "4'", 0.0);
    D223 = drawbar("d2_23", "2 2/3'", 0.0);
    D2 = drawbar("d2", "2'", 0.0);
    D135 = drawbar("d1_35", "1 3/5'", 0.0);
    D113 = drawbar("d1_13", "1 1/3'", 0.0);
    D1 = drawbar("d1", "1'", 0.0);
    PERC = switch("perc", "Percussion", true);
    PSOFT = switch("perc_soft", "Soft", false);
    PFAST = switch("perc_fast", "Fast", true);
    PTHIRD = switch("perc_third", "Third", true);
    VIB = choice("vibrato", "Vibrato", &["Off", "V1", "V2", "V3", "C1", "C2", "C3"], 6);
    CLICK = dial("click", "Key click", 5.0);
    LEAK = dial("leakage", "Leakage", 3.0);
    DRIVE = dial("drive", "Drive", 3.0);
    ROTOR = choice("rotor", "Rotary", &["Bypass", "Brake", "Slow", "Fast"], 2);
    MICS = dial("mics", "Mic spread", 7.0);
    ROOM = dial("room", "Room", 2.0);
    TUNE = knob("tune", "Tune", -100.0, 100.0, 1.0, " ct", 0.0);
    VOL = dial("volume", "Volume", 7.0);
}

static INFO: Info = Info {
    name: "Vintage Tonewheel Organ",
    low: 36,
    high: 96,
    params: SPECS,
    presets: &[
        Preset { name: "Jazz trio 888", values: &[] },
        Preset { name: "Full shout", values: &[("d4", 8.0), ("d2_23", 8.0), ("d2", 8.0), ("d1_35", 8.0), ("d1_13", 8.0), ("d1", 8.0), ("perc", 0.0), ("rotor", 3.0), ("drive", 5.0)] },
        Preset { name: "Gospel swell", values: &[("d4", 6.0), ("d1_13", 4.0), ("d1", 8.0), ("perc", 0.0), ("drive", 4.0), ("room", 4.0)] },
        Preset { name: "Rock grind", values: &[("d4", 8.0), ("d2_23", 3.0), ("perc", 0.0), ("vibrato", 0.0), ("drive", 8.5), ("rotor", 2.0)] },
        Preset { name: "Whistle ballad", values: &[("d16", 0.0), ("d5_13", 0.0), ("d4", 2.0), ("perc", 0.0), ("vibrato", 3.0), ("drive", 1.0), ("room", 5.0), ("click", 2.0)] },
        Preset { name: "Pale Bach", values: &[("d16", 6.0), ("d5_13", 8.0), ("d8", 8.0), ("d4", 6.0), ("perc", 1.0), ("perc_soft", 1.0), ("perc_third", 0.0), ("vibrato", 4.0), ("drive", 2.0), ("room", 5.0)] },
        Preset { name: "Dry combo", values: &[("d4", 5.0), ("rotor", 0.0), ("vibrato", 6.0), ("room", 1.0), ("drive", 2.0)] },
    ],
};

const WHEELS: usize = 91;
const PAD: usize = 96;
/// Drawbar pitches in semitones from the 8' one.
const FEET: [i32; 9] = [-12, 7, 0, 12, 19, 24, 28, 31, 36];

/// Driving and driven gear teeth, C to B.
const GEARS: [(f64, f64); 12] = [
    (85.0, 104.0), (71.0, 82.0), (67.0, 73.0), (105.0, 108.0), (103.0, 100.0), (84.0, 77.0),
    (74.0, 64.0), (98.0, 80.0), (96.0, 74.0), (88.0, 64.0), (67.0, 46.0), (108.0, 70.0),
];

/// Frequency of wheel 0 to 90. The shaft turns 20 times a second.
pub fn wheel_hz(wheel: usize) -> f64 {
    if wheel < 84 {
        let (a, b) = GEARS[wheel % 12];
        20.0 * (2 << (wheel / 12)) as f64 * a / b
    } else {
        // The top seven have 192 teeth and use the gears of F to B.
        let (a, b) = GEARS[wheel % 12 + 5];
        20.0 * 192.0 * a / b
    }
}

/// Which wheel a key (0 to 60) gets for a drawbar, with both foldbacks.
pub fn wheel_for(key: usize, bar: usize) -> usize {
    let mut w = key as i32 + 12 + FEET[bar];
    while w < 12 {
        w += 12;
    }
    while w >= WHEELS as i32 {
        w -= 12;
    }
    w as usize
}

#[derive(Clone, Copy, Default)]
struct Contact {
    wait: u16,
    closed: bool,
}

/// One rotating source heard by two microphones.
struct Rotor {
    angle: f32,
    hz: f32,
    target: f32,
    up: f32,
    down: f32,
    line: Delay,
    radius: f32,
    am: f32,
    shade: [OnePole; 2],
}

impl Rotor {
    fn new(sr: f32, radius_m: f32, am: f32, up: f32, down: f32) -> Self {
        Rotor {
            angle: 0.0,
            hz: 0.0,
            target: 0.0,
            up: pole(up, sr),
            down: pole(down, sr),
            line: Delay::new((0.006 * sr) as usize),
            radius: radius_m / 343.0 * sr,
            am,
            shade: [OnePole::new(3000.0, sr); 2],
        }
    }
    #[inline]
    fn run(&mut self, x: f32, spread: f32, sr: f32) -> [f32; 2] {
        let k = if self.target > self.hz { self.up } else { self.down };
        self.hz += (self.target - self.hz) * k;
        self.angle = (self.angle + self.hz / sr).fract();
        self.line.push(x);
        let mut out = [0.0; 2];
        for (ch, o) in out.iter_mut().enumerate() {
            let mic = (ch as f32 - 0.5) * 0.5 * spread;
            let facing = (std::f32::consts::TAU * (self.angle + mic)).cos();
            let y = self.line.tap(self.radius * (1.6 - facing));
            // Turned away, the source is quieter and duller.
            let near = 0.5 + 0.5 * facing;
            let dull = self.shade[ch].lp(y);
            *o = (dull + (y - dull) * (0.35 + 0.65 * near)) * (1.0 - self.am * (1.0 - near));
        }
        out
    }
}

pub struct Organ {
    sr: f32,
    p: [f32; SPECS.len()],
    re: [f32; PAD],
    im: [f32; PAD],
    c: [f32; PAD],
    s: [f32; PAD],
    wheel_level: [f32; PAD],
    gain: [f32; PAD],
    target: [f32; PAD],
    perc_gain: [f32; PAD],
    perc_target: [f32; PAD],
    keys: [bool; 61],
    contacts: [[Contact; 9]; 61],
    settle: bool,
    dirty: bool,
    perc_env: f32,
    perc_armed: bool,
    tuned: f32,
    line: Delay,
    line_lp: OnePole,
    scan: f32,
    depth: Smooth,
    dry: Smooth,
    wet: Smooth,
    drive: Drive,
    low: [OnePole; 2],
    horn_hp: OnePole,
    horn: Rotor,
    drum: Rotor,
    cabinet: Smooth,
    room: Room,
    vol: Smooth,
    swell: Smooth,
    flip: bool,
    rng: Rng,
}

impl Organ {
    fn tune(&mut self, ct: f32) {
        self.tuned = ct;
        for w in 0..WHEELS {
            let a = std::f64::consts::TAU * wheel_hz(w) * 2f64.powf(ct as f64 / 1200.0) / self.sr as f64;
            self.c[w] = a.cos() as f32;
            self.s[w] = a.sin() as f32;
        }
    }

    /// Works out how loud each wheel is from the closed contacts.
    fn wire(&mut self) {
        self.dirty = false;
        self.target = [0.0; PAD];
        let perc = self.p[PERC] > 0.5;
        // With percussion at normal volume the drawbars drop a little, and the
        // 1' contact is borrowed to trigger it.
        let duck = if perc && self.p[PSOFT] < 0.5 { 0.72 } else { 1.0 };
        let leak = self.p[LEAK] / 10.0;
        let leak = leak * leak * 0.035;
        for bar in 0..9 {
            let d = self.p[D16 + bar];
            if d < 0.01 || (bar == 8 && perc) {
                continue;
            }
            // About 3 dB a step.
            let g = db((d - 8.0) * 3.0) * duck * (d.min(1.0));
            for key in 0..61 {
                if self.contacts[key][bar].closed {
                    let w = wheel_for(key, bar);
                    // Resistance wires: a wheel shared by many keys robs itself.
                    self.target[w] += g / (1.0 + 0.12 * self.target[w]);
                    for n in [w.wrapping_sub(1), w + 1, w.wrapping_sub(12), w + 12, w + 24] {
                        if n < WHEELS {
                            self.target[n] += g * leak;
                        }
                    }
                }
            }
        }
        for w in 0..WHEELS {
            self.target[w] *= self.wheel_level[w];
        }
        let bar = if self.p[PTHIRD] > 0.5 { 4 } else { 3 };
        self.perc_target = [0.0; PAD];
        if perc {
            for key in 0..61 {
                if self.keys[key] {
                    self.perc_target[wheel_for(key, bar)] += 1.0;
                }
            }
        }
    }

    fn speeds(&mut self) {
        let mut mode = self.p[ROTOR] as usize;
        if self.flip && mode > 0 {
            mode = if mode == 3 { 2 } else { 3 };
        }
        let (horn, drum) = [(0.0, 0.0), (0.0, 0.0), (0.81, 0.67), (6.7, 5.75)][mode];
        self.horn.target = horn;
        self.drum.target = drum;
        self.cabinet.set(if mode == 0 { 0.0 } else { 1.0 });
    }
}

impl Engine for Organ {
    const INFO: &'static Info = &INFO;

    fn new(sr: f32) -> Self {
        let mut rng = Rng::new(11);
        let mut o = Organ {
            sr,
            p: std::array::from_fn(|i| SPECS[i].default),
            re: [0.0; PAD],
            im: [0.0; PAD],
            c: [0.0; PAD],
            s: [0.0; PAD],
            wheel_level: [0.0; PAD],
            gain: [0.0; PAD],
            target: [0.0; PAD],
            perc_gain: [0.0; PAD],
            perc_target: [0.0; PAD],
            keys: [false; 61],
            contacts: [[Contact::default(); 9]; 61],
            settle: false,
            dirty: true,
            perc_env: 0.0,
            perc_armed: true,
            tuned: 0.0,
            line: Delay::new((0.003 * sr) as usize),
            line_lp: OnePole::new(6500.0, sr),
            scan: 0.0,
            depth: Smooth::new(0.0, 0.02, sr),
            dry: Smooth::new(1.0, 0.02, sr),
            wet: Smooth::new(0.0, 0.02, sr),
            drive: Drive::new(sr),
            low: [OnePole::new(800.0, sr); 2],
            horn_hp: OnePole::new(800.0, sr),
            horn: Rotor::new(sr, 0.19, 0.55, 0.35, 0.6),
            drum: Rotor::new(sr, 0.14, 0.35, 1.9, 1.5),
            cabinet: Smooth::new(1.0, 0.03, sr),
            room: Room::new(sr, 1.0),
            vol: Smooth::new(0.0, 0.03, sr),
            swell: Smooth::new(1.0, 0.03, sr),
            flip: false,
            rng: rng.clone(),
        };
        for w in 0..WHEELS {
            let a = rng.bi() * std::f32::consts::PI;
            o.re[w] = a.cos();
            o.im[w] = a.sin();
            // Filter spread from wheel to wheel, and a gentle roll-off on top.
            let top = (w as f32 - 54.0).max(0.0) * -0.11;
            o.wheel_level[w] = db(rng.bi() * 0.8 + top);
        }
        o.tune(0.0);
        o.speeds();
        o
    }

    fn set_params(&mut self, v: &[f32]) {
        if self.p[..=PTHIRD] != v[..=PTHIRD] || self.p[LEAK] != v[LEAK] {
            self.dirty = true;
        }
        self.p.copy_from_slice(v);
        if v[TUNE] != self.tuned {
            self.tune(v[TUNE]);
        }
        let vib = v[VIB] as usize;
        let depth = [0.0, 0.33, 0.62, 1.0][if vib == 0 { 0 } else { (vib - 1) % 3 + 1 }];
        self.depth.set(depth);
        let (dry, wet) = if vib == 0 { (1.0, 0.0) } else if vib <= 3 { (0.0, 1.0) } else { (0.6, 0.6) };
        self.dry.set(dry);
        self.wet.set(wet);
        self.drive.set(v[DRIVE]);
        self.room.set(v[ROOM]);
        self.vol.set(volume(v[VOL]));
        self.speeds();
    }

    fn note_on(&mut self, note: u8, vel: f32) {
        if !(36..=96).contains(&note) {
            return;
        }
        let key = (note - 36) as usize;
        if self.p[PERC] > 0.5 && self.perc_armed {
            self.perc_env = if self.p[PSOFT] > 0.5 { 0.45 } else { 1.0 };
        }
        self.perc_armed = false;
        self.keys[key] = true;
        // A slow key drags the contacts shut one by one.
        let span = self.sr * (0.0012 + 0.011 * (1.0 - vel).powi(2));
        for c in self.contacts[key].iter_mut() {
            *c = Contact { wait: 1 + (self.rng.uni() * span) as u16, closed: false };
        }
        self.settle = true;
        self.dirty = true;
    }

    fn note_off(&mut self, note: u8) {
        if !(36..=96).contains(&note) {
            return;
        }
        let key = (note - 36) as usize;
        self.keys[key] = false;
        let span = self.sr * 0.003;
        for c in self.contacts[key].iter_mut() {
            c.wait = 1 + (self.rng.uni() * span) as u16;
        }
        self.settle = true;
        // Percussion only fires again once every key is up.
        self.perc_armed = !self.keys.iter().any(|k| *k);
    }

    fn control(&mut self, c: Control) {
        match c {
            // The pedal and the wheel both work the speed switch.
            Control::Pedal(down) => self.flip = down,
            Control::Wheel(w) => self.flip = w > 0.5,
            Control::Expression(x) => self.swell.set(0.06 + 0.94 * x * x),
            Control::AllOff => (36..=96).for_each(|n| self.note_off(n)),
            Control::Bend(_) => {}
        }
        self.speeds();
    }

    fn render(&mut self, left: &mut [f32], right: &mut [f32]) {
        let clicky = self.p[CLICK] / 10.0;
        // Fast edges click, slow ones do not.
        let edge = pole(0.0035 * (1.0 - clicky).powi(3) + 0.000_04, self.sr);
        let perc_fall = t60(if self.p[PFAST] > 0.5 { 0.42 } else { 1.5 }, self.sr);
        let rate = 6.87 / self.sr;
        let span = 0.001_05 * self.sr;
        let spread = self.p[MICS] / 10.0;
        for (l, r) in left.iter_mut().zip(right.iter_mut()) {
            if self.settle {
                let mut busy = false;
                for (key, contacts) in self.contacts.iter_mut().enumerate() {
                    for c in contacts.iter_mut().filter(|c| c.wait > 0) {
                        c.wait -= 1;
                        if c.wait == 0 {
                            c.closed = self.keys[key];
                            self.dirty = true;
                        } else {
                            busy = true;
                        }
                    }
                }
                self.settle = busy;
            }
            if self.dirty {
                self.wire();
            }
            let mut sum = [0.0f32; 8];
            let mut perc = [0.0f32; 8];
            for w in (0..PAD).step_by(8) {
                let re: &mut [f32; 8] = (&mut self.re[w..w + 8]).try_into().unwrap();
                let im: &mut [f32; 8] = (&mut self.im[w..w + 8]).try_into().unwrap();
                let c: &[f32; 8] = self.c[w..w + 8].try_into().unwrap();
                let s: &[f32; 8] = self.s[w..w + 8].try_into().unwrap();
                let g: &mut [f32; 8] = (&mut self.gain[w..w + 8]).try_into().unwrap();
                let t: &[f32; 8] = self.target[w..w + 8].try_into().unwrap();
                let p: &mut [f32; 8] = (&mut self.perc_gain[w..w + 8]).try_into().unwrap();
                let pt: &[f32; 8] = self.perc_target[w..w + 8].try_into().unwrap();
                for k in 0..8 {
                    let a = re[k] * c[k] - im[k] * s[k];
                    im[k] = re[k] * s[k] + im[k] * c[k];
                    re[k] = a;
                    g[k] += (t[k] - g[k]) * edge + TINY;
                    sum[k] += im[k] * g[k];
                    p[k] += (pt[k] - p[k]) * 0.025 + TINY;
                    perc[k] += im[k] * p[k];
                }
            }
            self.perc_env = self.perc_env * perc_fall + TINY;
            let x = (sum.iter().sum::<f32>() + perc.iter().sum::<f32>() * self.perc_env * 1.5) * 0.055;

            // Scanner: a pickup arm sweeping back and forth along a delay line.
            self.line.push(self.line_lp.lp(x));
            self.scan = (self.scan + rate).fract();
            let tri = 1.0 - (2.0 * self.scan - 1.0).abs();
            let wet = self.line.tap(1.0 + tri * span * self.depth.next());
            let y = x * self.dry.next() + wet * self.wet.next();

            let y = self.drive.run(y * self.swell.next() * 1.5) * 0.9;
            let cab = self.cabinet.next();
            let bass = self.low[0].lp(y);
            let bass = self.low[1].lp(bass);
            let treble = self.horn_hp.hp(y);
            let h = self.horn.run(treble, spread, self.sr);
            let d = self.drum.run(bass, spread * 0.6, self.sr);
            let g = self.vol.next();
            *l = (y * 0.75 * (1.0 - cab) + (h[0] + d[0] * 1.15) * cab) * g;
            *r = (y * 0.75 * (1.0 - cab) + (h[1] + d[1] * 1.15) * cab) * g;
        }
        // Rounding would slowly change the size of the circle each wheel draws.
        for w in 0..WHEELS {
            let fix = 1.5 - 0.5 * (self.re[w] * self.re[w] + self.im[w] * self.im[w]);
            self.re[w] *= fix;
            self.im[w] *= fix;
        }
        self.room.run(left, right);
    }
}
