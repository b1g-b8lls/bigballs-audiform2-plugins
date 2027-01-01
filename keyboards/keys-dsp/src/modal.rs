//! Banks of decaying sine waves, the core of both string instruments.

use crate::BLOCK;

const LANES: usize = 8;
pub const MAX_MODES: usize = 128;

/// Eight-wide sums that many voices can add to before they are collapsed.
pub type Wide = [[f32; LANES]; BLOCK];

pub fn collapse(wide: &Wide, out: &mut [f32]) {
    for (o, w) in out.iter_mut().zip(wide) {
        *o = w.iter().sum();
    }
}

#[derive(Clone, Copy)]
pub struct Mode {
    pub hz: f32,
    pub amp: f32,
    /// Starting phase in radians; 0 starts at zero and rises.
    pub phase: f32,
    pub t60: f32,
    pub left: f32,
    pub right: f32,
}

#[derive(Clone)]
pub struct Bank {
    n: usize,
    live: usize,
    re: [f32; MAX_MODES],
    im: [f32; MAX_MODES],
    cr: [f32; MAX_MODES],
    ci: [f32; MAX_MODES],
    gl: [f32; MAX_MODES],
    gr: [f32; MAX_MODES],
}

impl Default for Bank {
    fn default() -> Self {
        let z = [0.0; MAX_MODES];
        Bank { n: 0, live: 0, re: z, im: z, cr: z, ci: z, gl: z, gr: z }
    }
}

impl Bank {
    pub fn clear(&mut self) {
        self.n = 0;
        self.live = 0;
    }
    /// Add modes from low to high, so silent high ones can be dropped early.
    pub fn push(&mut self, m: Mode, sr: f32) {
        if self.n == MAX_MODES || m.hz > sr * 0.45 {
            return;
        }
        let i = self.n;
        let w = std::f32::consts::TAU * m.hz / sr;
        let r = crate::common::t60(m.t60, sr);
        self.re[i] = m.amp * m.phase.cos();
        self.im[i] = m.amp * m.phase.sin();
        self.cr[i] = r * w.cos();
        self.ci[i] = r * w.sin();
        self.gl[i] = m.left;
        self.gr[i] = m.right;
        self.n += 1;
        self.live = self.n;
    }
    pub fn len(&self) -> usize {
        self.n
    }
    pub fn is_empty(&self) -> bool {
        self.live == 0
    }
    /// Scales every mode's frequency by `pitch` and replaces its decay time.
    pub fn retune(&mut self, pitch: f32, sr: f32, t60: impl Fn(f32, usize) -> f32) {
        for i in 0..self.live {
            let w = self.ci[i].atan2(self.cr[i]) * pitch;
            let r = crate::common::t60(t60(w * sr / std::f32::consts::TAU, i), sr);
            self.cr[i] = r * w.cos();
            self.ci[i] = r * w.sin();
        }
    }
    /// Kicks the modes with an impulse of the given strength.
    pub fn excite(&mut self, strength: impl Fn(usize) -> f32) {
        for i in 0..self.n {
            self.re[i] += strength(i);
        }
        self.live = self.n;
    }
    pub fn render(&mut self, left: &mut Wide, right: &mut Wide, len: usize) {
        let mut start = 0;
        while start < self.live {
            let get = |a: &[f32; MAX_MODES]| -> [f32; LANES] { a[start..start + LANES].try_into().unwrap() };
            let (mut re, mut im) = (get(&self.re), get(&self.im));
            let (cr, ci, gl, gr) = (get(&self.cr), get(&self.ci), get(&self.gl), get(&self.gr));
            for (l, r) in left[..len].iter_mut().zip(right[..len].iter_mut()) {
                for k in 0..LANES {
                    let a = re[k] * cr[k] - im[k] * ci[k];
                    im[k] = re[k] * ci[k] + im[k] * cr[k];
                    re[k] = a;
                    l[k] += im[k] * gl[k];
                    r[k] += im[k] * gr[k];
                }
            }
            self.re[start..start + LANES].copy_from_slice(&re);
            self.im[start..start + LANES].copy_from_slice(&im);
            start += LANES;
        }
        while self.live > 0 {
            let i = self.live - 1;
            if self.re[i] * self.re[i] + self.im[i] * self.im[i] > 1e-13 {
                break;
            }
            self.re[i] = 0.0;
            self.im[i] = 0.0;
            self.live -= 1;
        }
    }
}

/// Undamped strings that ring along with whatever is played into them.
pub struct Sympathy {
    n: usize,
    re: [f32; 192],
    im: [f32; 192],
    c: [f32; 192],
    s: [f32; 192],
    free: f32,
    damped: f32,
    now: f32,
}

impl Sympathy {
    pub fn new(sr: f32) -> Self {
        let mut y = Sympathy {
            n: 0,
            re: [0.0; 192],
            im: [0.0; 192],
            c: [0.0; 192],
            s: [0.0; 192],
            free: crate::common::t60(3.5, sr),
            damped: crate::common::t60(0.25, sr),
            now: 0.0,
        };
        for key in 28..76 {
            for partial in 1..=4 {
                let w = std::f32::consts::TAU * crate::common::note_hz(key as f32) * partial as f32 * 1.0007 / sr;
                y.c[y.n] = w.cos();
                y.s[y.n] = w.sin();
                y.n += 1;
            }
        }
        y
    }
    pub fn render(&mut self, input: &[f32], pedal: bool, gain: f32, l: &mut [f32], r: &mut [f32]) {
        let target = if pedal { self.free } else { self.damped };
        self.now = target;
        let feed = if pedal { 0.000_03 } else { 0.0 };
        let d = self.now;
        for (t, &x) in input.iter().enumerate() {
            let x = x * feed;
            let mut even = [0.0f32; LANES];
            let mut odd = [0.0f32; LANES];
            for (chunk, (re, im)) in self.re.chunks_exact_mut(LANES).zip(self.im.chunks_exact_mut(LANES)).enumerate() {
                let c = &self.c[chunk * LANES..chunk * LANES + LANES];
                let s = &self.s[chunk * LANES..chunk * LANES + LANES];
                let acc = if chunk % 2 == 0 { &mut even } else { &mut odd };
                for k in 0..LANES {
                    let a = (re[k] * c[k] - im[k] * s[k]) * d + x;
                    im[k] = (re[k] * s[k] + im[k] * c[k]) * d + crate::common::TINY;
                    re[k] = a;
                    acc[k] += im[k];
                }
            }
            let (e, o): (f32, f32) = (even.iter().sum(), odd.iter().sum());
            l[t] += (e + 0.4 * o) * gain;
            r[t] += (o + 0.4 * e) * gain;
        }
    }
}
