//! Program EQ: a passive program equaliser with a valve make-up stage.
//!
//! The control set follows the published layout of the classic passive
//! program EQ: a low shelf at 20, 30, 60 or 100 Hz with separate boost and
//! cut that may run together, a high peak boost at 3 to 16 kHz with a
//! bandwidth control, and a high shelf cut at 5, 10 or 20 kHz. Boost and
//! cut sit at slightly different corners, and the boost is a little
//! stronger, so using both gives a lift with a dip just above it.

use crate::biquad::{Biquad, Coeffs, DcBlock};

pub const LOW_FREQS: [f64; 4] = [20.0, 30.0, 60.0, 100.0];
pub const HIGH_FREQS: [f64; 7] = [3_000.0, 4_000.0, 5_000.0, 8_000.0, 10_000.0, 12_000.0, 16_000.0];
pub const CUT_FREQS: [f64; 3] = [5_000.0, 10_000.0, 20_000.0];

/// Knob values run 0 to 10 as on the hardware panel.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EqSettings {
    /// Index into [`LOW_FREQS`].
    pub low_freq: usize,
    pub low_boost: f64,
    pub low_cut: f64,
    /// Index into [`HIGH_FREQS`].
    pub high_freq: usize,
    pub high_boost: f64,
    /// 0 (sharp) to 10 (broad).
    pub bandwidth: f64,
    /// Index into [`CUT_FREQS`].
    pub cut_freq: usize,
    pub high_cut: f64,
    /// Valve make-up colour, 0 (clean) to 1.
    pub valve: f64,
}

impl Default for EqSettings {
    fn default() -> Self {
        EqSettings {
            low_freq: 2,
            low_boost: 0.0,
            low_cut: 0.0,
            high_freq: 3,
            high_boost: 0.0,
            bandwidth: 5.0,
            cut_freq: 1,
            high_cut: 0.0,
            valve: 0.3,
        }
    }
}

/// Maximum boost per knob at 10, dB.
const LOW_BOOST_MAX: f64 = 13.5;
/// Kept under the boost so that both at once still lift the lowest octave.
const LOW_CUT_MAX: f64 = 10.5;
const HIGH_BOOST_MAX: f64 = 16.0;
const HIGH_CUT_MAX: f64 = 16.0;

#[derive(Clone, Copy)]
struct Chan {
    boost: Biquad,
    cut: Biquad,
    peak: Biquad,
    shelf: Biquad,
    dc: DcBlock,
}

#[derive(Clone)]
pub struct ProgramEq {
    rate: f64,
    set: EqSettings,
    chans: [Chan; 2],
}

impl ProgramEq {
    pub fn new(rate: f64, set: EqSettings) -> ProgramEq {
        let c = Chan {
            boost: Biquad::default(),
            cut: Biquad::default(),
            peak: Biquad::default(),
            shelf: Biquad::default(),
            dc: DcBlock::new(rate),
        };
        let mut eq = ProgramEq { rate, set, chans: [c; 2] };
        eq.set(set);
        eq
    }

    pub fn settings(&self) -> EqSettings {
        self.set
    }

    /// The linear curve (no valve) as filter coefficients, in order.
    pub fn coeffs(&self) -> [Coeffs; 4] {
        let c = &self.chans[0];
        [c.boost.c, c.cut.c, c.peak.c, c.shelf.c]
    }

    pub fn set(&mut self, s: EqSettings) {
        self.set = s;
        let r = self.rate;
        let lf = LOW_FREQS[s.low_freq.min(3)];
        let hf = HIGH_FREQS[s.high_freq.min(6)];
        let cf = CUT_FREQS[s.cut_freq.min(2)];
        let k = |v: f64| (v / 10.0).clamp(0.0, 1.0);
        // The cut shelf is broader and reaches higher than the boost, and is
        // a little weaker where both are full, which makes the lift with a
        // dip above it when both are used.
        let boost = Coeffs::low_shelf(lf, 1.0, LOW_BOOST_MAX * k(s.low_boost), r);
        let cut = Coeffs::low_shelf(lf * 2.0, 0.4, -LOW_CUT_MAX * k(s.low_cut), r);
        // Bandwidth 0..10 maps to Q 2.5..0.5. Boost broadens a little as it rises.
        let q = 2.5 - 2.0 * k(s.bandwidth);
        let q = q * (1.0 - 0.25 * k(s.high_boost));
        let peak = Coeffs::peak(hf.min(r * 0.45), q.max(0.3), HIGH_BOOST_MAX * k(s.high_boost), r);
        let shelf = Coeffs::high_shelf(cf.min(r * 0.45), 0.5, -HIGH_CUT_MAX * k(s.high_cut), r);
        for c in &mut self.chans {
            c.boost.c = boost;
            c.cut.c = cut;
            c.peak.c = peak;
            c.shelf.c = shelf;
        }
    }

    pub fn reset(&mut self) {
        for c in &mut self.chans {
            c.boost.reset();
            c.cut.reset();
            c.peak.reset();
            c.shelf.reset();
            c.dc.reset();
        }
    }

    /// The valve make-up: mostly 2nd harmonic, rising with level.
    #[inline]
    fn valve(x: f64, amt: f64) -> f64 {
        let a = 0.08 * amt;
        let y = x + a * x * x - 0.02 * amt * x * x * x;
        y.clamp(-4.0, 4.0)
    }

    #[inline]
    pub fn tick(&mut self, frame: [f64; 2]) -> [f64; 2] {
        let amt = self.set.valve.clamp(0.0, 1.0);
        let mut out = [0.0; 2];
        for (i, c) in self.chans.iter_mut().enumerate() {
            let y = c.shelf.tick(c.peak.tick(c.cut.tick(c.boost.tick(frame[i]))));
            out[i] = if amt > 0.0 { c.dc.tick(Self::valve(y, amt)) } else { y };
        }
        out
    }
}
