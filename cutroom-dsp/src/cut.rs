//! The cutting stage: what the lathe did to protect the cutter head and
//! keep the groove playable.
//!
//! - RIAA pre-emphasis feeds the detector of a fast HF limiter, so it reacts
//!   to treble the way the cutter "sees" it. The limiter turns down only the
//!   highs (a dynamic high shelf), so the net effect is limiting that bites
//!   on loud, sustained treble and leaves everything else alone.
//! - An elliptical filter sums the side signal to mono below 30, 70, 250 or
//!   700 Hz, which keeps vertical groove excursion in check.
//! - Optional playback colour: stylus HF loss and surface noise.

use crate::biquad::{db_to_gain, gain_to_db, Biquad, Coeffs};
use crate::Noise;

/// The RIAA recording time constants, plus the customary 3.18 us pole
/// that keeps the recording curve finite at high frequencies.
pub const T1: f64 = 3180e-6;
pub const T2: f64 = 318e-6;
pub const T3: f64 = 75e-6;
pub const T4: f64 = 3.18e-6;

pub const ELLIPTICAL_FREQS: [f64; 4] = [30.0, 70.0, 250.0, 700.0];

/// Bilinear transform of an analog biquad `(b2 s^2 + b1 s + b0) / (a2 s^2 + a1 s + a0)`.
fn bilinear(b: [f64; 3], a: [f64; 3], rate: f64) -> Coeffs {
    let k = 2.0 * rate;
    let k2 = k * k;
    let d = |c: [f64; 3]| [c[2] * k2 + c[1] * k + c[0], 2.0 * (c[0] - c[2] * k2), c[2] * k2 - c[1] * k + c[0]];
    let bb = d(b);
    let aa = d(a);
    Coeffs { b0: bb[0] / aa[0], b1: bb[1] / aa[0], b2: bb[2] / aa[0], a1: aa[1] / aa[0], a2: aa[2] / aa[0] }
}

/// RIAA recording (pre-emphasis) curve, 0 dB at 1 kHz.
pub fn riaa_record(rate: f64) -> Coeffs {
    let num = [1.0, T1 + T3, T1 * T3];
    let den = [1.0, T2 + T4, T2 * T4];
    let mut c = bilinear(num, den, rate);
    let g = db_to_gain(-c.response_db(1_000.0, rate));
    c.b0 *= g;
    c.b1 *= g;
    c.b2 *= g;
    c
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    /// Album level: about 2 to 3 dB over the 7 cm/s reference.
    Lp,
    /// Single level: about 4 to 5 dB over the reference, so 2 dB hotter.
    Single,
}

impl Format {
    /// Extra drive into the chain's limiter for this format, dB.
    pub fn drive_db(self) -> f64 {
        match self {
            Format::Lp => 0.0,
            Format::Single => 2.0,
        }
    }
}

/// The cutting system's character. Generic types, not models.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lathe {
    /// The radio-ready American cut: the deep bass rolled off below about
    /// 40 Hz to save groove space, the HF limiter set to bite 2 dB sooner,
    /// and a slight lift near 1.5 kHz where an older moving-coil head's
    /// main resonance sat (its feedback kept most, not all, of it down).
    Commercial,
    /// The high-fidelity cut: flat from 30 Hz to 15 kHz within a dB, bass
    /// kept down to 30 Hz, the limiter as set.
    HiFi,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CutSettings {
    pub format: Format,
    pub lathe: Lathe,
    /// Index into [`ELLIPTICAL_FREQS`]; `None` leaves the bass in stereo.
    pub mono_below: Option<usize>,
    /// HF limiter threshold on the pre-emphasised signal, dBFS. Lower bites more.
    pub hf_limit_db: f64,
    /// Stylus loss and surface noise.
    pub playback: bool,
}

impl Default for CutSettings {
    fn default() -> Self {
        CutSettings { format: Format::Lp, lathe: Lathe::HiFi, mono_below: Some(1), hf_limit_db: 0.0, playback: false }
    }
}

#[derive(Clone)]
pub struct CuttingStage {
    rate: f64,
    set: CutSettings,
    pre: [Biquad; 2],
    highs: [Biquad; 2],
    side_hp: [Biquad; 2],
    stylus: [Biquad; 2],
    lathe_hp: [Biquad; 4],
    lathe_peak: [Biquad; 2],
    hf_gr: f64,
    att: f64,
    rel: f64,
    noise: Noise,
    noise_tilt: [Biquad; 2],
    last_hf_gr: f64,
}

impl CuttingStage {
    pub fn new(rate: f64, set: CutSettings) -> CuttingStage {
        let mut c = CuttingStage {
            rate,
            set,
            pre: [Biquad::new(riaa_record(rate)); 2],
            highs: [Biquad::new(Coeffs::highpass(5_000.0_f64.min(rate * 0.4), 0.7, rate)); 2],
            side_hp: [Biquad::default(); 2],
            stylus: [Biquad::new(Coeffs::lowpass(14_000.0_f64.min(rate * 0.45), 0.7, rate)); 2],
            lathe_hp: [Biquad::default(); 4],
            lathe_peak: [Biquad::default(); 2],
            hf_gr: 0.0,
            att: 1.0 - (-1.0 / (0.0005 * rate)).exp(),
            rel: 1.0 - (-1.0 / (0.060 * rate)).exp(),
            noise: Noise::new(0x1ac9_e2b1),
            noise_tilt: [Biquad::new(Coeffs::lowpass(6_000.0_f64.min(rate * 0.45), 0.5, rate)); 2],
            last_hf_gr: 0.0,
        };
        c.set(set);
        c
    }

    pub fn settings(&self) -> CutSettings {
        self.set
    }

    pub fn set(&mut self, set: CutSettings) {
        self.set = set;
        // Two Butterworth sections: 24 dB/oct below the corner.
        let (hp_hz, peak_db) = match set.lathe {
            Lathe::Commercial => (40.0, 0.8),
            Lathe::HiFi => (18.0, 0.0),
        };
        let q = [0.541, 1.307];
        for (i, b) in self.lathe_hp.iter_mut().enumerate() {
            b.c = Coeffs::highpass(hp_hz, q[i % 2], self.rate);
        }
        for b in &mut self.lathe_peak {
            b.c = Coeffs::peak(1_500.0, 0.8, peak_db, self.rate);
        }
        if let Some(i) = set.mono_below {
            let f = ELLIPTICAL_FREQS[i.min(3)];
            // Two cascaded Butterworth sections: 24 dB/oct below the corner.
            let c = Coeffs::highpass(f, std::f64::consts::FRAC_1_SQRT_2, self.rate);
            self.side_hp = [Biquad::new(c); 2];
        }
    }

    pub fn reset(&mut self) {
        for b in self.pre.iter_mut().chain(&mut self.highs).chain(&mut self.side_hp).chain(&mut self.stylus).chain(&mut self.lathe_hp).chain(&mut self.lathe_peak) {
            b.reset();
        }
        self.hf_gr = 0.0;
    }

    /// HF gain reduction in the last frame, dB.
    pub fn hf_reduction_db(&self) -> f64 {
        self.last_hf_gr
    }

    #[inline]
    pub fn tick(&mut self, frame: [f64; 2]) -> [f64; 2] {
        // Elliptical filter.
        let [mut l, mut r] = frame;
        if self.set.mono_below.is_some() {
            let m = (l + r) * 0.5;
            let s0 = self.side_hp[0].tick((l - r) * 0.5);
            let s = self.side_hp[1].tick(s0);
            l = m + s;
            r = m - s;
        }

        // The cutting system's own response.
        let l0 = self.lathe_hp[0].tick(l);
        let l1 = self.lathe_hp[1].tick(l0);
        l = self.lathe_peak[0].tick(l1);
        let r0 = self.lathe_hp[2].tick(r);
        let r1 = self.lathe_hp[3].tick(r0);
        r = self.lathe_peak[1].tick(r1);

        // HF limiter: detect on the pre-emphasised signal, turn down only the highs.
        let pl = self.pre[0].tick(l);
        let pr = self.pre[1].tick(r);
        let earlier = if self.set.lathe == Lathe::Commercial { 2.0 } else { 0.0 };
        let over = gain_to_db(pl.abs().max(pr.abs())) - (self.set.hf_limit_db - earlier);
        let target = if over > 0.0 { over * 0.9 } else { 0.0 };
        let k = if target > self.hf_gr { self.att } else { self.rel };
        self.hf_gr += (target - self.hf_gr) * k;
        self.last_hf_gr = self.hf_gr;
        let g = db_to_gain(-self.hf_gr) - 1.0;
        let hl = self.highs[0].tick(l);
        let hr = self.highs[1].tick(r);
        l += g * hl;
        r += g * hr;

        if self.set.playback {
            l = self.stylus[0].tick(l) + self.noise_tilt[0].tick(self.noise.sample() * 0.0008);
            r = self.stylus[1].tick(r) + self.noise_tilt[1].tick(self.noise.sample() * 0.0008);
        }
        [l, r]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn riaa_matches_published_points() {
        // Recording curve relative to 1 kHz (Boden's table, playback signs flipped).
        let rate = 192_000.0;
        let c = riaa_record(rate);
        let at = |f| c.response_db(f, rate);
        assert!((at(1_000.0)).abs() < 0.01);
        assert!((at(100.0) + 13.1).abs() < 0.3, "100 Hz: {}", at(100.0));
        assert!((at(10_000.0) - 13.7).abs() < 0.3, "10 kHz: {}", at(10_000.0));
        assert!((at(20_000.0) - 19.6).abs() < 0.6, "20 kHz: {}", at(20_000.0));
    }
}
