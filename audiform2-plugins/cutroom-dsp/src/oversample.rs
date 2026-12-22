//! 2x and 4x oversampling for the nonlinear stages, built from linear-phase
//! half-band FIR filters (windowed sinc, Blackman window).

const TAPS: usize = 63;
const HALF: usize = TAPS.div_ceil(2);

fn design() -> [f64; TAPS] {
    let m = (TAPS - 1) as f64 / 2.0;
    let mut h = [0.0; TAPS];
    let mut sum = 0.0;
    for (n, v) in h.iter_mut().enumerate() {
        let t = n as f64 - m;
        let sinc = if t == 0.0 {
            1.0
        } else {
            let a = std::f64::consts::PI * 0.5 * t;
            a.sin() / a
        };
        let x = 2.0 * std::f64::consts::PI * n as f64 / (TAPS - 1) as f64;
        let w = 0.42 - 0.5 * x.cos() + 0.08 * (2.0 * x).cos();
        *v = 0.5 * sinc * w;
        sum += *v;
    }
    for v in h.iter_mut() {
        *v /= sum;
    }
    h
}

#[derive(Clone)]
struct Up {
    even: [f64; HALF],
    odd: [f64; HALF],
    hist: [f64; HALF],
}

impl Up {
    fn new(h: &[f64; TAPS]) -> Up {
        let mut even = [0.0; HALF];
        let mut odd = [0.0; HALF];
        for k in 0..HALF {
            even[k] = 2.0 * h[2 * k];
            if 2 * k + 1 < TAPS {
                odd[k] = 2.0 * h[2 * k + 1];
            }
        }
        Up { even, odd, hist: [0.0; HALF] }
    }

    #[inline]
    fn tick(&mut self, x: f64) -> [f64; 2] {
        self.hist.copy_within(0..HALF - 1, 1);
        self.hist[0] = x;
        let mut a = 0.0;
        let mut b = 0.0;
        for k in 0..HALF {
            a += self.even[k] * self.hist[k];
            b += self.odd[k] * self.hist[k];
        }
        [a, b]
    }
}

#[derive(Clone)]
struct Down {
    h: [f64; TAPS],
    hist: [f64; TAPS],
}

impl Down {
    fn new(h: &[f64; TAPS]) -> Down {
        Down { h: *h, hist: [0.0; TAPS] }
    }

    #[inline]
    fn tick(&mut self, x: [f64; 2]) -> f64 {
        self.hist.copy_within(0..TAPS - 2, 2);
        self.hist[1] = x[0];
        self.hist[0] = x[1];
        let mut y = 0.0;
        for i in 0..TAPS {
            y += self.h[i] * self.hist[i];
        }
        y
    }
}

/// Runs a per-sample nonlinearity at 1x, 2x or 4x the host rate.
#[derive(Clone)]
pub struct Oversampler {
    factor: usize,
    up1: Up,
    up2: Up,
    down1: Down,
    down2: Down,
}

impl Oversampler {
    /// `factor` is 1, 2 or 4 (other values round down to one of those).
    pub fn new(factor: usize) -> Oversampler {
        let h = design();
        let factor = match factor {
            0 | 1 => 1,
            2 | 3 => 2,
            _ => 4,
        };
        Oversampler {
            factor,
            up1: Up::new(&h),
            up2: Up::new(&h),
            down1: Down::new(&h),
            down2: Down::new(&h),
        }
    }

    pub fn factor(&self) -> usize {
        self.factor
    }

    /// Latency in host-rate samples.
    pub fn latency(&self) -> usize {
        match self.factor {
            1 => 0,
            2 => TAPS - 1,
            _ => (TAPS - 1) + (TAPS - 1) / 2,
        }
        .div_ceil(2)
    }

    /// Processes one host-rate sample through `f` at the oversampled rate.
    #[inline]
    pub fn tick(&mut self, x: f64, mut f: impl FnMut(f64) -> f64) -> f64 {
        match self.factor {
            1 => f(x),
            2 => {
                let u = self.up1.tick(x);
                self.down1.tick([f(u[0]), f(u[1])])
            }
            _ => {
                let u = self.up1.tick(x);
                // The 2x stream runs through one more 2x stage, in order.
                let a = self.up2.tick(u[0]);
                let p = self.down2.tick([f(a[0]), f(a[1])]);
                let b = self.up2.tick(u[1]);
                let q = self.down2.tick([f(b[0]), f(b[1])]);
                self.down1.tick([p, q])
            }
        }
    }
}
