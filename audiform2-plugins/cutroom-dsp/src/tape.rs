//! Tape replay: the master tape played back on a 1960s machine.
//!
//! Record pre-emphasis, soft asymmetric saturation (mostly 2nd and 3rd
//! harmonic), replay de-emphasis, a low-frequency head bump, a gentle HF
//! roll-off, wow and flutter from one transport, and optional hiss. All
//! values are tuning starting points from the spec, not measurements.

use crate::biquad::{db_to_gain, Biquad, Coeffs, DcBlock};
use crate::oversample::Oversampler;
use crate::Noise;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Speed {
    Ips15,
    Ips30,
}

/// Which kind of mastering machine plays the tape. Generic period types,
/// not any one model: what differs is the replay standard and electronics.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Machine {
    /// American valve deck of the 1950s-60s: NAB curve (3180 + 50 us at
    /// 15 ips), valve electronics with transformers (more even harmonics),
    /// a broad, low head bump and a soft top.
    UsValve,
    /// British valve deck: CCIR curve (35 us at 15 ips, no low-frequency
    /// time constant), so the treble is pre-emphasised less and saturates
    /// later, a tighter bump and a smoother top.
    UkValve,
    /// American transistor deck of the late 1960s: NAB curve, solid-state
    /// electronics (fewer even harmonics, odd ones when pushed), a flatter
    /// and more extended response.
    UsTransistor,
}

impl Machine {
    pub const ALL: [Machine; 3] = [Machine::UsValve, Machine::UkValve, Machine::UsTransistor];
}

/// What the machine type changes, for one speed.
#[derive(Clone, Copy, Debug)]
struct Voice {
    /// HF pre-emphasis corner, from the replay time constant, Hz.
    emph_hz: f64,
    /// How much the record side lifts the treble, dB.
    emph_db: f64,
    /// NAB's 3180 us: lows recorded lower and lifted on replay, dB.
    lf_emph_db: f64,
    /// Asymmetry of the curve: more gives more even harmonics.
    bias: f64,
    /// Head bump frequency multiplier and Q.
    bump_mul: f64,
    bump_q: f64,
    /// Replay top end, Hz.
    hf_hz: f64,
    /// Transformer: low-frequency weighted soft saturation, 0 for none.
    transformer: f64,
}

fn voice(m: Machine, speed: Speed) -> Voice {
    // At 30 ips both standards share 17.5 us (about 9.1 kHz).
    let fast = speed == Speed::Ips30;
    let tc = |us: f64| 1e6 / (std::f64::consts::TAU * us);
    match m {
        Machine::UsValve => Voice {
            emph_hz: if fast { tc(17.5) } else { tc(50.0) },
            emph_db: 8.0,
            lf_emph_db: if fast { 0.0 } else { 3.0 },
            bias: 0.14,
            bump_mul: 1.0,
            bump_q: 0.9,
            hf_hz: if fast { 20_000.0 } else { 16_000.0 },
            transformer: 0.35,
        },
        Machine::UkValve => Voice {
            emph_hz: if fast { tc(17.5) } else { tc(35.0) },
            emph_db: 7.0,
            lf_emph_db: 0.0,
            bias: 0.11,
            bump_mul: 1.1,
            bump_q: 1.3,
            hf_hz: if fast { 21_000.0 } else { 17_500.0 },
            transformer: 0.25,
        },
        Machine::UsTransistor => Voice {
            emph_hz: if fast { tc(17.5) } else { tc(50.0) },
            emph_db: 8.0,
            lf_emph_db: if fast { 0.0 } else { 3.0 },
            bias: 0.05,
            bump_mul: 0.9,
            bump_q: 1.1,
            hf_hz: if fast { 22_000.0 } else { 19_000.0 },
            transformer: 0.0,
        },
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TapeSettings {
    pub machine: Machine,
    pub speed: Speed,
    /// Drive into the tape, dB (0 to +12). 0 dB is light saturation.
    pub drive_db: f64,
    /// Wow and flutter amount, 0 (off) to 1 (about 0.05% flutter, 0.03% wow).
    pub flutter: f64,
    /// Hiss level in dBFS; `None` for no hiss.
    pub hiss_db: Option<f64>,
    /// Head bump height, dB.
    pub bump_db: f64,
}

impl Default for TapeSettings {
    fn default() -> Self {
        TapeSettings { machine: Machine::UsValve, speed: Speed::Ips15, drive_db: 3.0, flutter: 1.0, hiss_db: None, bump_db: 1.5 }
    }
}

const DELAY_LEN: usize = 8192;

/// The transport's fixed delay, around which wow and flutter swing.
pub const BASE_DELAY_S: f64 = 0.002;

#[derive(Clone)]
struct Chan {
    pre: Biquad,
    de: Biquad,
    lf_pre: Biquad,
    lf_de: Biquad,
    xf_lp: crate::biquad::OnePole,
    bump: Biquad,
    lows: Biquad,
    highs: Biquad,
    dc: DcBlock,
    os: Oversampler,
    line: Box<[f64; DELAY_LEN]>,
}

#[derive(Clone)]
pub struct Tape {
    rate: f64,
    set: TapeSettings,
    chans: [Chan; 2],
    voice: Voice,
    pos: usize,
    wow_phase: f64,
    flutter_phase: f64,
    noise: Noise,
    hiss_tilt: [Biquad; 2],
}

impl Tape {
    pub fn new(rate: f64, oversample: usize, set: TapeSettings) -> Tape {
        let chan = Chan {
            pre: Biquad::default(),
            de: Biquad::default(),
            lf_pre: Biquad::default(),
            lf_de: Biquad::default(),
            xf_lp: crate::biquad::OnePole::new(120.0, rate),
            bump: Biquad::default(),
            lows: Biquad::default(),
            highs: Biquad::default(),
            dc: DcBlock::new(rate),
            os: Oversampler::new(oversample),
            line: Box::new([0.0; DELAY_LEN]),
        };
        let mut t = Tape {
            rate,
            set,
            chans: [chan.clone(), chan],
            voice: voice(set.machine, set.speed),
            pos: 0,
            wow_phase: 0.0,
            flutter_phase: 0.0,
            noise: Noise::new(0x5eed_7a9e),
            hiss_tilt: [Biquad::default(); 2],
        };
        t.set(set);
        t
    }

    pub fn settings(&self) -> TapeSettings {
        self.set
    }

    /// Changes the settings; filter memories are kept, so it can run live.
    pub fn set(&mut self, set: TapeSettings) {
        self.set = set;
        let r = self.rate;
        let v = voice(set.machine, set.speed);
        self.voice = v;
        let bump_hz = match set.speed {
            Speed::Ips15 => 50.0,
            Speed::Ips30 => 100.0,
        } * v.bump_mul;
        let emph = v.emph_hz.min(r * 0.4);
        for c in &mut self.chans {
            c.pre.c = Coeffs::high_shelf(emph, 0.7, v.emph_db, r);
            c.de.c = Coeffs::high_shelf(emph, 0.7, -v.emph_db, r);
            c.lf_pre.c = Coeffs::low_shelf(50.0, 0.7, -v.lf_emph_db, r);
            c.lf_de.c = Coeffs::low_shelf(50.0, 0.7, v.lf_emph_db, r);
            c.bump.c = Coeffs::peak(bump_hz, v.bump_q, set.bump_db, r);
            c.lows.c = Coeffs::highpass(bump_hz * 0.35, 0.7, r);
            c.highs.c = Coeffs::lowpass(v.hf_hz.min(r * 0.45), 0.6, r);
        }
        for h in &mut self.hiss_tilt {
            h.c = Coeffs::high_shelf(4_000.0, 0.7, 6.0, r);
        }
    }

    pub fn reset(&mut self) {
        for c in &mut self.chans {
            c.pre.reset();
            c.de.reset();
            c.lf_pre.reset();
            c.lf_de.reset();
            c.xf_lp.reset();
            c.bump.reset();
            c.lows.reset();
            c.highs.reset();
            c.dc.reset();
            c.line.fill(0.0);
        }
    }

    /// The asymmetric tape curve, unity gain for small signals.
    #[inline]
    fn curve(x: f64, g: f64, bias: f64) -> f64 {
        let y = (g * (x + bias)).tanh() - (g * bias).tanh();
        y / (g * (1.0 - (g * bias).tanh().powi(2)))
    }

    /// An output transformer: the lows (below about 120 Hz) round off
    /// softly when they are big; the rest passes unchanged.
    #[inline]
    fn transformer(x: f64, low: f64, amount: f64) -> f64 {
        if amount <= 0.0 {
            return x;
        }
        let k = amount * 2.0;
        let soft = (low * k).tanh() / k;
        x - low + soft
    }

    #[inline]
    pub fn tick(&mut self, frame: [f64; 2]) -> [f64; 2] {
        let g = db_to_gain(self.set.drive_db) * 0.9;
        // One transport: the same speed wobble for both channels.
        let tau = std::f64::consts::TAU;
        self.wow_phase = (self.wow_phase + 0.55 / self.rate) % 1.0;
        self.flutter_phase = (self.flutter_phase + 6.3 / self.rate) % 1.0;
        let amt = self.set.flutter.clamp(0.0, 2.0);
        // Delay swing (s) for a speed deviation d at frequency f: d / (2 pi f).
        let wow = 0.0003 * amt / (tau * 0.55) * (tau * self.wow_phase).sin();
        let flt = 0.0005 * amt / (tau * 6.3) * (tau * self.flutter_phase).sin();
        let delay = (BASE_DELAY_S + wow + flt) * self.rate;
        let hiss = self.set.hiss_db.map(db_to_gain);

        let pos = self.pos;
        let v = self.voice;
        let mut out = [0.0; 2];
        for (i, c) in self.chans.iter_mut().enumerate() {
            let x = c.pre.tick(c.lf_pre.tick(frame[i]));
            let y = c.os.tick(x, |s| Self::curve(s, g, v.bias));
            let y = c.lf_de.tick(c.de.tick(c.dc.tick(y)));
            let low = c.xf_lp.tick(y);
            let y = Self::transformer(y, low, v.transformer);
            let y = c.highs.tick(c.lows.tick(c.bump.tick(y)));
            c.line[pos] = y;
            let rd = pos as f64 - delay;
            let rd = rd.rem_euclid(DELAY_LEN as f64);
            let i0 = rd.floor() as usize % DELAY_LEN;
            let i1 = (i0 + 1) % DELAY_LEN;
            let fr = rd - rd.floor();
            let mut v = c.line[i0] + (c.line[i1] - c.line[i0]) * fr;
            if let Some(h) = hiss {
                v += self.hiss_tilt[i].tick(self.noise.sample() * h);
            }
            out[i] = v;
        }
        self.pos = (pos + 1) % DELAY_LEN;
        out
    }
}
