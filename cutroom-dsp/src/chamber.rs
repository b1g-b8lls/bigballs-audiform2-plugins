//! Chamber: a live echo chamber on a send and return.
//!
//! The studios of the period fed a speaker in a hard-walled room and brought
//! two microphones back on a return fader. This stage follows that signal
//! path with textbook parts, not any one room or product:
//!
//! - the send is the mono sum, band-limited the way a chamber speaker and
//!   microphones were (a high-pass near 150 Hz and a low-pass set by Tone);
//! - a pre-delay, as when the send went through a tape machine first;
//! - a short chain of allpass diffusers for the dense early bounces off
//!   hard walls;
//! - an eight-line feedback delay network (a Hadamard matrix, each line
//!   losing level so the tail falls 60 dB in Decay seconds, and a one-pole
//!   in each loop so the highs die first, as they do in plaster);
//! - two decorrelated outputs, like two microphones in the room, added to
//!   the dry signal at the Return level. The dry path is never touched.

use crate::biquad::{Biquad, Coeffs, OnePole};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ChamberSettings {
    /// Return level, 0 (off) to 1 (the room as loud as the dry signal).
    pub return_level: f64,
    /// Time for the tail to fall 60 dB at mid frequencies, seconds.
    pub decay_s: f64,
    /// Delay before the send reaches the room, milliseconds.
    pub predelay_ms: f64,
    /// Upper limit of the room's response, Hz. Darker rooms sit lower.
    pub tone_hz: f64,
}

impl Default for ChamberSettings {
    fn default() -> Self {
        ChamberSettings { return_level: 0.0, decay_s: 1.8, predelay_ms: 30.0, tone_hz: 5_000.0 }
    }
}

impl ChamberSettings {
    pub fn is_neutral(&self) -> bool {
        self.return_level <= 1e-6
    }
}

pub const DECAY_RANGE: (f64, f64) = (0.3, 4.5);
pub const PREDELAY_MAX_MS: f64 = 250.0;
pub const TONE_RANGE: (f64, f64) = (2_000.0, 10_000.0);

/// Loop lengths in ms, mutually prime at common rates: a room a few metres
/// across, as the chambers of the time were.
const LINES_MS: [f64; 8] = [29.7, 37.1, 41.1, 43.7, 53.9, 59.3, 67.1, 73.1];
/// Allpass diffusers: (ms, gain).
const DIFFUSERS: [(f64, f64); 4] = [(4.77, 0.7), (3.59, 0.7), (12.73, 0.6), (9.31, 0.6)];

#[derive(Clone)]
struct Delay {
    buf: Vec<f64>,
    pos: usize,
}

impl Delay {
    fn new(len: usize) -> Delay {
        Delay { buf: vec![0.0; len.max(1)], pos: 0 }
    }
    /// The sample written `buf.len()` ticks ago.
    #[inline]
    fn read(&self) -> f64 {
        self.buf[self.pos]
    }
    #[inline]
    fn write(&mut self, x: f64) {
        self.buf[self.pos] = x;
        self.pos = (self.pos + 1) % self.buf.len();
    }
    fn reset(&mut self) {
        self.buf.iter_mut().for_each(|v| *v = 0.0);
    }
}

#[derive(Clone)]
pub struct Chamber {
    rate: f64,
    set: ChamberSettings,
    send_hp: Biquad,
    send_lp: Biquad,
    pre: Vec<f64>,
    pre_pos: usize,
    pre_len: usize,
    diff: Vec<(Delay, f64)>,
    lines: Vec<Delay>,
    damp: Vec<OnePole>,
    gains: [f64; 8],
}

impl Chamber {
    pub fn new(rate: f64, set: ChamberSettings) -> Chamber {
        let n = |ms: f64| (ms * 0.001 * rate).round() as usize;
        let mut c = Chamber {
            rate,
            set,
            send_hp: Biquad::new(Coeffs::highpass(150.0, 0.6, rate)),
            send_lp: Biquad::default(),
            pre: vec![0.0; n(PREDELAY_MAX_MS) + 2],
            pre_pos: 0,
            pre_len: 0,
            diff: DIFFUSERS.iter().map(|&(ms, g)| (Delay::new(n(ms)), g)).collect(),
            lines: LINES_MS.iter().map(|&ms| Delay::new(n(ms))).collect(),
            damp: (0..8).map(|_| OnePole::new(set.tone_hz, rate)).collect(),
            gains: [0.0; 8],
        };
        c.set(set);
        c
    }

    pub fn settings(&self) -> ChamberSettings {
        self.set
    }

    pub fn set(&mut self, set: ChamberSettings) {
        let nyq = self.rate * 0.45;
        let tone = set.tone_hz.clamp(TONE_RANGE.0, TONE_RANGE.1).min(nyq);
        self.send_lp.c = Coeffs::lowpass(tone, 0.6, self.rate);
        // The loop filters sit an octave above the send's top, so the highs
        // that do get in fade faster than the mids, not all at once.
        for d in &mut self.damp {
            d.set_freq((tone * 2.0).min(nyq), self.rate);
        }
        let decay = set.decay_s.clamp(DECAY_RANGE.0, DECAY_RANGE.1);
        for (g, line) in self.gains.iter_mut().zip(&self.lines) {
            let secs = line.buf.len() as f64 / self.rate;
            *g = 10f64.powf(-3.0 * secs / decay);
        }
        self.pre_len = ((set.predelay_ms.clamp(0.0, PREDELAY_MAX_MS) * 0.001 * self.rate).round() as usize).min(self.pre.len() - 1);
        self.set = set;
    }

    pub fn reset(&mut self) {
        self.send_hp.reset();
        self.send_lp.reset();
        self.pre.iter_mut().for_each(|v| *v = 0.0);
        self.diff.iter_mut().for_each(|(d, _)| d.reset());
        self.lines.iter_mut().for_each(Delay::reset);
        self.damp.iter_mut().for_each(OnePole::reset);
    }

    /// The room alone (the two microphones), for a mono send `x`.
    #[inline]
    pub fn wet(&mut self, x: f64) -> [f64; 2] {
        let mut s = self.send_lp.tick(self.send_hp.tick(x));
        // Pre-delay.
        let len = self.pre.len();
        self.pre[self.pre_pos] = s;
        s = self.pre[(self.pre_pos + len - self.pre_len) % len];
        self.pre_pos = (self.pre_pos + 1) % len;
        // Diffusion: Schroeder allpasses.
        for (d, g) in &mut self.diff {
            let z = d.read();
            let v = s + *g * z;
            d.write(v);
            s = z - *g * v;
        }
        // Feedback delay network.
        let mut o = [0.0; 8];
        for (i, line) in self.lines.iter().enumerate() {
            o[i] = line.read();
        }
        // Fast 8-point Hadamard, scaled to stay lossless.
        let mut h = o;
        let mut span = 1;
        while span < 8 {
            for i in (0..8).step_by(span * 2) {
                for j in i..i + span {
                    let (a, b) = (h[j], h[j + span]);
                    h[j] = a + b;
                    h[j + span] = a - b;
                }
            }
            span *= 2;
        }
        let k = 1.0 / 8f64.sqrt();
        for (((line, damp), g), hi) in self.lines.iter_mut().zip(&mut self.damp).zip(self.gains).zip(h) {
            let fb = damp.tick(hi * k) * g;
            line.write(fb + s * 0.5);
        }
        // Two microphones: different sign patterns over the lines.
        let l = o[0] - o[1] + o[2] + o[3] - o[4] + o[5] - o[6] + o[7];
        let r = o[0] + o[1] - o[2] + o[3] + o[4] - o[5] - o[6] - o[7];
        [l * 0.35, r * 0.35]
    }

    #[inline]
    pub fn tick(&mut self, frame: [f64; 2]) -> [f64; 2] {
        let w = self.wet((frame[0] + frame[1]) * 0.5);
        let g = self.set.return_level.clamp(0.0, 1.0);
        [frame[0] + w[0] * g, frame[1] + w[1] * g]
    }
}
