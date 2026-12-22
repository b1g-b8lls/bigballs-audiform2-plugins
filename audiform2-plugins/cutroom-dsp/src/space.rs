//! Space: mid-side width that leaves the bass and the mono sum alone.
//!
//! A textbook mid-side technique, not any one product's method: the side
//! signal (L - R) / 2 is split at a crossover, the part above it is scaled
//! by Width and can take a gentle high shelf ("Side Air"), and the part
//! below it passes untouched. The mid signal is never touched, so a mono
//! fold (L + R) is exactly what it was without the stage.

use crate::biquad::{Biquad, Coeffs, OnePole};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SpaceSettings {
    /// Side level above the crossover: 1 leaves it, 0 is mono, 2 doubles it.
    pub width: f64,
    /// The crossover, Hz: side content below it is left as it is.
    pub width_above_hz: f64,
    /// High shelf on the widened side only, dB (0 to +4).
    pub side_air_db: f64,
}

impl Default for SpaceSettings {
    fn default() -> Self {
        SpaceSettings { width: 1.0, width_above_hz: 200.0, side_air_db: 0.0 }
    }
}

impl SpaceSettings {
    /// True when the stage changes nothing.
    pub fn is_neutral(&self) -> bool {
        (self.width - 1.0).abs() < 1e-9 && self.side_air_db.abs() < 1e-9
    }
}

#[derive(Clone)]
pub struct Space {
    rate: f64,
    set: SpaceSettings,
    split: OnePole,
    air: Biquad,
}

impl Space {
    pub fn new(rate: f64, set: SpaceSettings) -> Space {
        let mut s = Space { rate, set, split: OnePole::new(set.width_above_hz.clamp(20.0, rate * 0.4), rate), air: Biquad::default() };
        s.set(set);
        s
    }

    pub fn settings(&self) -> SpaceSettings {
        self.set
    }

    pub fn set(&mut self, set: SpaceSettings) {
        self.split.set_freq(set.width_above_hz.clamp(20.0, self.rate * 0.4), self.rate);
        self.air.c = Coeffs::high_shelf(5_000.0_f64.min(self.rate * 0.4), 0.6, set.side_air_db.clamp(0.0, 6.0), self.rate);
        self.set = set;
    }

    pub fn reset(&mut self) {
        self.split.reset();
        self.air.reset();
    }

    #[inline]
    pub fn tick(&mut self, frame: [f64; 2]) -> [f64; 2] {
        let m = (frame[0] + frame[1]) * 0.5;
        let s = (frame[0] - frame[1]) * 0.5;
        // Complementary split: low + high is exactly s.
        let low = self.split.tick(s);
        let high = s - low;
        let high = self.air.tick(high) * self.set.width.clamp(0.0, 2.0);
        let s = low + high;
        [m + s, m - s]
    }
}
