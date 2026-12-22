//! The two valve limiters.
//!
//! - [`VariMu`]: a variable-mu limiter (Chain A). A soft knee whose ratio
//!   rises from about 1.5:1 on small overshoots to about 20:1 on loud ones,
//!   and six time constants: attack 0.2 to 0.8 ms, release 0.3 s up to a
//!   program-dependent 25 s (published figures for the classic six-position
//!   switch).
//! - [`CuttingLimiter`]: a cutting-room peak limiter (Chain B). Slow or Fast
//!   attack, six recovery steps, input and output in 2 dB steps, and a
//!   five-step Weighting control that tilts the detector toward treble. No
//!   millisecond values survive for the original, so its times are
//!   starting points.
//!
//! Both run a push-pull valve gain cell, so the colour they add is mostly
//! odd harmonic and grows with gain reduction.

use crate::biquad::{db_to_gain, gain_to_db, Biquad, Coeffs};
use crate::oversample::Oversampler;

/// How a stereo signal is detected and limited.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Link {
    /// Both sides share one detector, so the image does not shift.
    LeftRight,
    /// Mid and side are limited on their own detectors, then decoded.
    MidSide,
}

/// Attack (s) and up to three release stages (release s, stage attack s).
/// Later stages only build up on sustained material, which is what makes
/// positions 5 and 6 program-dependent.
#[derive(Clone, Copy, Debug)]
struct Times {
    attack: f64,
    stages: [(f64, f64); 3],
    n: usize,
}

const VARI_MU_TIMES: [Times; 6] = [
    Times { attack: 0.0002, stages: [(0.3, 0.0), (0.0, 0.0), (0.0, 0.0)], n: 1 },
    Times { attack: 0.0002, stages: [(0.8, 0.0), (0.0, 0.0), (0.0, 0.0)], n: 1 },
    Times { attack: 0.0004, stages: [(2.0, 0.0), (0.0, 0.0), (0.0, 0.0)], n: 1 },
    Times { attack: 0.0008, stages: [(5.0, 0.0), (0.0, 0.0), (0.0, 0.0)], n: 1 },
    Times { attack: 0.0004, stages: [(2.0, 0.0), (10.0, 0.4), (0.0, 0.0)], n: 2 },
    Times { attack: 0.0002, stages: [(0.3, 0.0), (10.0, 0.4), (25.0, 3.0)], n: 3 },
];

fn coef(t: f64, rate: f64) -> f64 {
    if t <= 0.0 {
        1.0
    } else {
        1.0 - (-1.0 / (t * rate)).exp()
    }
}

/// Smooths a gain-reduction target (dB, positive = reduction).
#[derive(Clone, Copy, Debug, Default)]
struct Smoother {
    att: f64,
    rel: [f64; 3],
    stage_att: [f64; 3],
    n: usize,
    gr: [f64; 3],
}

impl Smoother {
    fn new(t: Times, rate: f64) -> Smoother {
        let mut s = Smoother { n: t.n, ..Default::default() };
        s.retime(t, rate);
        s
    }

    fn retime(&mut self, t: Times, rate: f64) {
        self.att = coef(t.attack, rate);
        self.n = t.n;
        for i in 0..3 {
            self.rel[i] = coef(t.stages[i].0, rate);
            self.stage_att[i] = if i == 0 { self.att } else { coef(t.stages[i].1, rate) };
        }
    }

    #[inline]
    fn tick(&mut self, target: f64) -> f64 {
        let mut out = 0.0f64;
        for i in 0..self.n {
            let g = &mut self.gr[i];
            let k = if target > *g { self.stage_att[i] } else { self.rel[i] };
            *g += (target - *g) * k;
            out = out.max(*g);
        }
        out
    }

    fn reset(&mut self) {
        self.gr = [0.0; 3];
    }
}

/// The push-pull valve cell: unity for small signals, odd-harmonic colour
/// that grows with gain reduction.
#[inline]
fn push_pull(x: f64, gr_db: f64) -> f64 {
    let k = 0.25 + 0.03 * gr_db.min(20.0);
    (k * x).tanh() / k
}

/// Rising-ratio soft knee: gain reduction (dB) for an overshoot (dB).
#[inline]
fn vari_mu_curve(over_db: f64) -> f64 {
    const KNEE: f64 = 4.0;
    // Soft-plus gives a smooth start around the threshold.
    let o = KNEE * (1.0 + (over_db / KNEE).exp()).ln();
    let ratio = 1.5 + 18.5 * (1.0 - (-o / 14.0).exp());
    o - o / ratio
}

/// Hard-ish limiter knee: gain reduction (dB) for an overshoot (dB).
#[inline]
fn peak_curve(over_db: f64) -> f64 {
    const KNEE: f64 = 2.0;
    const RATIO: f64 = 20.0;
    let o = if over_db < -KNEE / 2.0 {
        0.0
    } else if over_db > KNEE / 2.0 {
        over_db
    } else {
        (over_db + KNEE / 2.0).powi(2) / (2.0 * KNEE)
    };
    o - o / RATIO
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VariMuSettings {
    pub input_db: f64,
    pub threshold_db: f64,
    /// Time constant, 0 to 5 (positions 1 to 6).
    pub time: usize,
    pub link: Link,
    pub output_db: f64,
}

impl Default for VariMuSettings {
    fn default() -> Self {
        VariMuSettings { input_db: 0.0, threshold_db: -14.0, time: 1, link: Link::LeftRight, output_db: 0.0 }
    }
}

#[derive(Clone)]
pub struct VariMu {
    rate: f64,
    set: VariMuSettings,
    smooth: [Smoother; 2],
    os: [Oversampler; 2],
    last_gr: f64,
}

impl VariMu {
    pub fn new(rate: f64, oversample: usize, set: VariMuSettings) -> VariMu {
        let t = VARI_MU_TIMES[set.time.min(5)];
        VariMu {
            rate,
            set,
            smooth: [Smoother::new(t, rate); 2],
            os: [Oversampler::new(oversample), Oversampler::new(oversample)],
            last_gr: 0.0,
        }
    }

    pub fn settings(&self) -> VariMuSettings {
        self.set
    }

    pub fn set(&mut self, set: VariMuSettings) {
        if set.time != self.set.time {
            let t = VARI_MU_TIMES[set.time.min(5)];
            for s in &mut self.smooth {
                s.retime(t, self.rate);
            }
        }
        self.set = set;
    }

    pub fn reset(&mut self) {
        for s in &mut self.smooth {
            s.reset();
        }
    }

    /// The deepest gain reduction in the last frame, dB.
    pub fn gain_reduction_db(&self) -> f64 {
        self.last_gr
    }

    #[inline]
    pub fn tick(&mut self, frame: [f64; 2]) -> [f64; 2] {
        let gin = db_to_gain(self.set.input_db);
        let gout = db_to_gain(self.set.output_db);
        let thr = self.set.threshold_db;
        let (a, b) = match self.set.link {
            Link::LeftRight => (frame[0] * gin, frame[1] * gin),
            Link::MidSide => ((frame[0] + frame[1]) * 0.5 * gin, (frame[0] - frame[1]) * 0.5 * gin),
        };
        let (ga, gb) = match self.set.link {
            Link::LeftRight => {
                let lvl = gain_to_db(a.abs().max(b.abs()));
                let gr = self.smooth[0].tick(vari_mu_curve(lvl - thr));
                (gr, gr)
            }
            Link::MidSide => {
                let ga = self.smooth[0].tick(vari_mu_curve(gain_to_db(a.abs()) - thr));
                let gb = self.smooth[1].tick(vari_mu_curve(gain_to_db(b.abs()) - thr));
                (ga, gb)
            }
        };
        self.last_gr = ga.max(gb);
        let ya = self.os[0].tick(a * db_to_gain(-ga), |s| push_pull(s, ga)) * gout;
        let yb = self.os[1].tick(b * db_to_gain(-gb), |s| push_pull(s, gb)) * gout;
        match self.set.link {
            Link::LeftRight => [ya, yb],
            Link::MidSide => [ya + yb, ya - yb],
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OperatingTime {
    Slow,
    Fast,
}

pub const RECOVERY: [f64; 6] = [0.1, 0.2, 0.4, 0.8, 1.5, 3.0];

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CuttingSettings {
    /// Input, dB, rounded to 2 dB steps.
    pub input_db: f64,
    pub operating: OperatingTime,
    /// Recovery, 0 to 5 (index into [`RECOVERY`]).
    pub recovery: usize,
    /// Weighting, 0 (flat) to 4 (most treble-sensitive).
    pub weighting: usize,
    pub link: Link,
    /// Output, dB, rounded to 2 dB steps.
    pub output_db: f64,
}

impl Default for CuttingSettings {
    fn default() -> Self {
        CuttingSettings {
            input_db: 0.0,
            operating: OperatingTime::Slow,
            recovery: 2,
            weighting: 1,
            link: Link::LeftRight,
            output_db: 0.0,
        }
    }
}

/// The level the cutting limiter starts to hold, dBFS.
pub const CUTTING_THRESHOLD_DB: f64 = -12.0;

fn step2(db: f64) -> f64 {
    (db / 2.0).round() * 2.0
}

#[derive(Clone)]
pub struct CuttingLimiter {
    rate: f64,
    set: CuttingSettings,
    smooth: [Smoother; 2],
    weight: [Biquad; 2],
    os: [Oversampler; 2],
    last_gr: f64,
}

impl CuttingLimiter {
    pub fn new(rate: f64, oversample: usize, set: CuttingSettings) -> CuttingLimiter {
        let mut l = CuttingLimiter {
            rate,
            set,
            smooth: [Smoother::default(); 2],
            weight: [Biquad::default(); 2],
            os: [Oversampler::new(oversample), Oversampler::new(oversample)],
            last_gr: 0.0,
        };
        l.set(set);
        l
    }

    pub fn settings(&self) -> CuttingSettings {
        self.set
    }

    pub fn set(&mut self, set: CuttingSettings) {
        self.set = set;
        let attack = match set.operating {
            OperatingTime::Fast => 0.001,
            OperatingTime::Slow => 0.010,
        };
        let t = Times {
            attack,
            stages: [(RECOVERY[set.recovery.min(5)], 0.0), (0.0, 0.0), (0.0, 0.0)],
            n: 1,
        };
        for s in &mut self.smooth {
            s.retime(t, self.rate);
        }
        let w = Coeffs::high_shelf(3_000.0, 0.6, 3.0 * set.weighting.min(4) as f64, self.rate);
        for b in &mut self.weight {
            b.c = w;
        }
    }

    pub fn reset(&mut self) {
        for s in &mut self.smooth {
            s.reset();
        }
        for b in &mut self.weight {
            b.reset();
        }
    }

    pub fn gain_reduction_db(&self) -> f64 {
        self.last_gr
    }

    #[inline]
    pub fn tick(&mut self, frame: [f64; 2]) -> [f64; 2] {
        let gin = db_to_gain(step2(self.set.input_db));
        let gout = db_to_gain(step2(self.set.output_db));
        let thr = CUTTING_THRESHOLD_DB;
        let ms = self.set.link == Link::MidSide;
        let (a, b) = if ms {
            ((frame[0] + frame[1]) * 0.5 * gin, (frame[0] - frame[1]) * 0.5 * gin)
        } else {
            (frame[0] * gin, frame[1] * gin)
        };
        let da = self.weight[0].tick(a).abs();
        let db = self.weight[1].tick(b).abs();
        let (ga, gb) = if ms {
            let ga = self.smooth[0].tick(peak_curve(gain_to_db(da) - thr));
            let gb = self.smooth[1].tick(peak_curve(gain_to_db(db) - thr));
            (ga, gb)
        } else {
            let gr = self.smooth[0].tick(peak_curve(gain_to_db(da.max(db)) - thr));
            (gr, gr)
        };
        self.last_gr = ga.max(gb);
        let ya = self.os[0].tick(a * db_to_gain(-ga), |s| push_pull(s, ga * 0.5)) * gout;
        let yb = self.os[1].tick(b * db_to_gain(-gb), |s| push_pull(s, gb * 0.5)) * gout;
        if ms {
            [ya + yb, ya - yb]
        } else {
            [ya, yb]
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ratio_rises_with_overshoot() {
        let r = |o: f64| o / (o - vari_mu_curve(o));
        assert!(r(3.0) < 3.0, "small overshoot ratio {}", r(3.0));
        assert!(r(30.0) > 8.0, "large overshoot ratio {}", r(30.0));
        assert!(vari_mu_curve(-20.0) < 0.05);
    }

    #[test]
    fn peak_curve_is_zero_below_knee() {
        assert_eq!(peak_curve(-3.0), 0.0);
        assert!((peak_curve(10.0) - 9.5).abs() < 1e-9);
    }
}
