//! Small building blocks: pitch, smoothing, filters, oversampling, noise.

use std::f32::consts::PI;

/// Keeps feedback paths away from denormal numbers, which are very slow on x86.
pub const TINY: f32 = 1e-18;

pub fn note_hz(note: f32) -> f32 {
    440.0 * ((note - 69.0) / 12.0).exp2()
}

pub fn cents(c: f32) -> f32 {
    (c / 1200.0).exp2()
}

pub fn db(d: f32) -> f32 {
    10f32.powf(d / 20.0)
}

/// Volume knob law: 0 is silent, 7 is unity, 10 is about +6 dB.
pub fn volume(dial: f32) -> f32 {
    let x = dial / 7.0;
    x * x
}

/// Per-sample factor that decays by 60 dB in `seconds`.
pub fn t60(seconds: f32, sr: f32) -> f32 {
    (-6.907_755 / (seconds.max(1e-4) * sr)).exp()
}

/// One-pole coefficient for a time constant.
pub fn pole(seconds: f32, sr: f32) -> f32 {
    1.0 - (-1.0 / (seconds.max(1e-6) * sr)).exp()
}

/// Leaves the signal alone up to 0.8 and rounds off what is above, below 1.0.
#[inline]
pub fn safety(x: f32) -> f32 {
    let a = x.abs();
    if a <= 0.8 {
        x
    } else {
        (0.8 + 0.2 * ((a - 0.8) / 0.2).tanh()).copysign(x)
    }
}

#[derive(Clone, Copy)]
pub struct Smooth {
    pub now: f32,
    target: f32,
    k: f32,
}

impl Smooth {
    pub fn new(value: f32, seconds: f32, sr: f32) -> Self {
        Smooth { now: value, target: value, k: pole(seconds, sr) }
    }
    pub fn set(&mut self, target: f32) {
        self.target = target;
    }
    pub fn target(&self) -> f32 {
        self.target
    }
    #[inline]
    pub fn next(&mut self) -> f32 {
        self.now += (self.target - self.now) * self.k;
        self.now
    }
}

#[derive(Clone)]
pub struct Rng(u32);

impl Rng {
    pub fn new(seed: u32) -> Self {
        Rng(seed.wrapping_mul(2_654_435_769) | 1)
    }
    /// -1 to 1
    #[inline]
    pub fn bi(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        self.0 as i32 as f32 / 2_147_483_648.0
    }
    /// 0 to 1
    #[inline]
    pub fn uni(&mut self) -> f32 {
        self.bi() * 0.5 + 0.5
    }
}

#[derive(Clone, Copy, Default)]
pub struct OnePole {
    k: f32,
    z: f32,
}

impl OnePole {
    pub fn new(hz: f32, sr: f32) -> Self {
        OnePole { k: 1.0 - (-2.0 * PI * hz / sr).exp(), z: 0.0 }
    }
    pub fn set(&mut self, hz: f32, sr: f32) {
        self.k = 1.0 - (-2.0 * PI * hz.min(sr * 0.49) / sr).exp();
    }
    #[inline]
    pub fn lp(&mut self, x: f32) -> f32 {
        self.z += (x - self.z) * self.k + TINY;
        self.z
    }
    #[inline]
    pub fn hp(&mut self, x: f32) -> f32 {
        x - self.lp(x)
    }
}

/// Trapezoidal state-variable filter.
#[derive(Clone, Copy, Default)]
pub struct Svf {
    g: f32,
    k: f32,
    a: f32,
    s1: f32,
    s2: f32,
}

impl Svf {
    pub fn new(hz: f32, q: f32, sr: f32) -> Self {
        let mut f = Svf::default();
        f.set(hz, q, sr);
        f
    }
    pub fn set(&mut self, hz: f32, q: f32, sr: f32) {
        self.g = (PI * (hz / sr).min(0.49)).tan();
        self.k = 1.0 / q;
        self.a = 1.0 / (1.0 + self.g * (self.g + self.k));
    }
    /// (low, band, high). The band output peaks at Q; scale by 1/Q for unity.
    #[inline]
    pub fn run(&mut self, x: f32) -> (f32, f32, f32) {
        let hp = (x - (self.g + self.k) * self.s1 - self.s2) * self.a;
        let bp = self.g * hp + self.s1;
        let lp = self.g * bp + self.s2;
        self.s1 = self.g * hp + bp + TINY;
        self.s2 = self.g * bp + lp;
        (lp, bp, hp)
    }
}

const TAPS: usize = 47;
const HALF: usize = TAPS.div_ceil(2);

/// Half-band FIR pair that runs a nonlinear stage at twice the sample rate.
#[derive(Clone)]
pub struct Twice {
    even: [f32; HALF],
    up: [f32; HALF],
    down_e: [f32; HALF],
    down_o: [f32; HALF],
    pos: usize,
}

impl Default for Twice {
    fn default() -> Self {
        // Every second tap of a half-band filter is zero apart from the centre,
        // so one branch is a plain delay. TAPS = 47 puts the centre at 23 (odd).
        let m = (TAPS - 1) as f64 / 2.0;
        let mut even = [0.0; HALF];
        let mut sum = 0.0;
        for (i, e) in even.iter_mut().enumerate() {
            let n = (2 * i) as f64;
            let t = (n - m) * std::f64::consts::FRAC_PI_2;
            let x = 2.0 * std::f64::consts::PI * n / (TAPS - 1) as f64;
            let w = 0.42 - 0.5 * x.cos() + 0.08 * (2.0 * x).cos();
            let h = t.sin() / t * w;
            sum += h;
            *e = h as f32;
        }
        even.iter_mut().for_each(|e| *e /= sum as f32);
        Twice { even, up: [0.0; HALF], down_e: [0.0; HALF], down_o: [0.0; HALF], pos: 0 }
    }
}

impl Twice {
    #[inline]
    fn fir(&self, h: &[f32; HALF]) -> f32 {
        let mut s = 0.0;
        for i in 0..HALF {
            s += self.even[i] * h[(self.pos + HALF - i) % HALF];
        }
        s
    }
    /// One input sample to two samples at double rate.
    #[inline]
    pub fn up(&mut self, x: f32) -> [f32; 2] {
        self.pos = (self.pos + 1) % HALF;
        self.up[self.pos] = x;
        [self.fir(&self.up), self.up[(self.pos + HALF - HALF / 2 + 1) % HALF]]
    }
    /// Two samples at double rate to one output sample. Call after [`Twice::up`],
    /// or after [`Twice::step`] when there is no input.
    #[inline]
    pub fn down(&mut self, x: [f32; 2]) -> f32 {
        self.down_e[self.pos] = x[1];
        self.down_o[self.pos] = x[0];
        0.5 * (self.fir(&self.down_e) + self.down_o[(self.pos + HALF - HALF / 2 + 1) % HALF])
    }
    #[inline]
    pub fn step(&mut self) {
        self.pos = (self.pos + 1) % HALF;
    }
}
