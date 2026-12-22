//! A second-order IIR section (transposed direct form II) with the usual
//! audio-EQ-cookbook designs, plus a one-pole low-pass and a DC blocker.

use std::f64::consts::PI;

/// Normalised biquad coefficients (`a0` = 1).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Coeffs {
    pub b0: f64,
    pub b1: f64,
    pub b2: f64,
    pub a1: f64,
    pub a2: f64,
}

impl Coeffs {
    pub const IDENTITY: Coeffs = Coeffs { b0: 1.0, b1: 0.0, b2: 0.0, a1: 0.0, a2: 0.0 };

    fn norm(b0: f64, b1: f64, b2: f64, a0: f64, a1: f64, a2: f64) -> Coeffs {
        Coeffs { b0: b0 / a0, b1: b1 / a0, b2: b2 / a0, a1: a1 / a0, a2: a2 / a0 }
    }

    fn w0(freq: f64, rate: f64) -> f64 {
        2.0 * PI * (freq / rate).clamp(1e-6, 0.4999)
    }

    pub fn lowpass(freq: f64, q: f64, rate: f64) -> Coeffs {
        let w = Self::w0(freq, rate);
        let (s, c) = w.sin_cos();
        let al = s / (2.0 * q);
        Self::norm((1.0 - c) / 2.0, 1.0 - c, (1.0 - c) / 2.0, 1.0 + al, -2.0 * c, 1.0 - al)
    }

    pub fn highpass(freq: f64, q: f64, rate: f64) -> Coeffs {
        let w = Self::w0(freq, rate);
        let (s, c) = w.sin_cos();
        let al = s / (2.0 * q);
        Self::norm((1.0 + c) / 2.0, -(1.0 + c), (1.0 + c) / 2.0, 1.0 + al, -2.0 * c, 1.0 - al)
    }

    pub fn peak(freq: f64, q: f64, gain_db: f64, rate: f64) -> Coeffs {
        let a = 10f64.powf(gain_db / 40.0);
        let w = Self::w0(freq, rate);
        let (s, c) = w.sin_cos();
        let al = s / (2.0 * q);
        Self::norm(1.0 + al * a, -2.0 * c, 1.0 - al * a, 1.0 + al / a, -2.0 * c, 1.0 - al / a)
    }

    /// Shelf with slope `s` (1 = steepest without overshoot).
    pub fn low_shelf(freq: f64, slope: f64, gain_db: f64, rate: f64) -> Coeffs {
        let a = 10f64.powf(gain_db / 40.0);
        let w = Self::w0(freq, rate);
        let (sn, c) = w.sin_cos();
        let al = sn / 2.0 * ((a + 1.0 / a) * (1.0 / slope - 1.0) + 2.0).max(0.0).sqrt();
        let sa = 2.0 * a.sqrt() * al;
        Self::norm(
            a * ((a + 1.0) - (a - 1.0) * c + sa),
            2.0 * a * ((a - 1.0) - (a + 1.0) * c),
            a * ((a + 1.0) - (a - 1.0) * c - sa),
            (a + 1.0) + (a - 1.0) * c + sa,
            -2.0 * ((a - 1.0) + (a + 1.0) * c),
            (a + 1.0) + (a - 1.0) * c - sa,
        )
    }

    pub fn high_shelf(freq: f64, slope: f64, gain_db: f64, rate: f64) -> Coeffs {
        let a = 10f64.powf(gain_db / 40.0);
        let w = Self::w0(freq, rate);
        let (sn, c) = w.sin_cos();
        let al = sn / 2.0 * ((a + 1.0 / a) * (1.0 / slope - 1.0) + 2.0).max(0.0).sqrt();
        let sa = 2.0 * a.sqrt() * al;
        Self::norm(
            a * ((a + 1.0) + (a - 1.0) * c + sa),
            -2.0 * a * ((a - 1.0) + (a + 1.0) * c),
            a * ((a + 1.0) + (a - 1.0) * c - sa),
            (a + 1.0) - (a - 1.0) * c + sa,
            2.0 * ((a - 1.0) - (a + 1.0) * c),
            (a + 1.0) - (a - 1.0) * c - sa,
        )
    }

    /// Magnitude in dB at `freq`.
    pub fn response_db(&self, freq: f64, rate: f64) -> f64 {
        let w = 2.0 * PI * freq / rate;
        let (z1r, z1i) = (w.cos(), -w.sin());
        let (z2r, z2i) = ((2.0 * w).cos(), -(2.0 * w).sin());
        let nr = self.b0 + self.b1 * z1r + self.b2 * z2r;
        let ni = self.b1 * z1i + self.b2 * z2i;
        let dr = 1.0 + self.a1 * z1r + self.a2 * z2r;
        let di = self.a1 * z1i + self.a2 * z2i;
        10.0 * ((nr * nr + ni * ni) / (dr * dr + di * di)).log10()
    }
}

/// One biquad's state.
#[derive(Clone, Copy, Debug)]
pub struct Biquad {
    pub c: Coeffs,
    z1: f64,
    z2: f64,
}

impl Default for Biquad {
    fn default() -> Self {
        Biquad::new(Coeffs::IDENTITY)
    }
}

impl Biquad {
    pub fn new(c: Coeffs) -> Biquad {
        Biquad { c, z1: 0.0, z2: 0.0 }
    }

    #[inline]
    pub fn tick(&mut self, x: f64) -> f64 {
        let y = self.c.b0 * x + self.z1;
        self.z1 = self.c.b1 * x - self.c.a1 * y + self.z2;
        self.z2 = self.c.b2 * x - self.c.a2 * y;
        y
    }

    pub fn reset(&mut self) {
        self.z1 = 0.0;
        self.z2 = 0.0;
    }
}

/// One-pole low-pass, used for gentle roll-offs and smoothing.
#[derive(Clone, Copy, Debug, Default)]
pub struct OnePole {
    k: f64,
    y: f64,
}

impl OnePole {
    pub fn new(freq: f64, rate: f64) -> OnePole {
        OnePole { k: 1.0 - (-2.0 * PI * freq / rate).exp(), y: 0.0 }
    }

    /// Moves the corner and keeps the state, so a live change does not click.
    pub fn set_freq(&mut self, freq: f64, rate: f64) {
        self.k = 1.0 - (-2.0 * PI * freq / rate).exp();
    }

    #[inline]
    pub fn tick(&mut self, x: f64) -> f64 {
        self.y += (x - self.y) * self.k;
        self.y
    }

    pub fn reset(&mut self) {
        self.y = 0.0;
    }
}

/// Removes DC that the lopsided valve and tape curves add.
#[derive(Clone, Copy, Debug, Default)]
pub struct DcBlock {
    r: f64,
    x1: f64,
    y1: f64,
}

impl DcBlock {
    pub fn new(rate: f64) -> DcBlock {
        DcBlock { r: 1.0 - 2.0 * PI * 8.0 / rate, x1: 0.0, y1: 0.0 }
    }

    #[inline]
    pub fn tick(&mut self, x: f64) -> f64 {
        let y = x - self.x1 + self.r * self.y1;
        self.x1 = x;
        self.y1 = y;
        y
    }

    pub fn reset(&mut self) {
        self.x1 = 0.0;
        self.y1 = 0.0;
    }
}

#[inline]
pub fn db_to_gain(db: f64) -> f64 {
    10f64.powf(db / 20.0)
}

#[inline]
pub fn gain_to_db(g: f64) -> f64 {
    20.0 * g.max(1e-12).log10()
}
