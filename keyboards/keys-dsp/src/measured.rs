//! Real pianos, taken apart.
//!
//! Keys all along two grands and two uprights were analysed offline: each partial
//! became one to three decaying sine waves with their own pitch, fade, and place in
//! the stereo picture, which together beat and fade like the two or three strings
//! of a real key. What the sine waves could not explain, mostly the hammer and the
//! case in the first moments, is kept as a short recording. The note recordings are
//! from the Versilian Community Sample Library, which is in the public domain (CC0).

use crate::common::*;
use crate::BLOCK;
use std::sync::OnceLock;

const LANES: usize = 8;
pub const MAX_RING: usize = 240;
const LAYERS: usize = 3;
const CHUNK: usize = 32;

struct Ringing {
    hz: f32,
    t60: f32,
    /// Left and right, each as the real and imaginary part at the start.
    gains: [f32; 4],
    /// Level in dB for each hammer speed that was recorded.
    level: [f32; LAYERS],
}

pub struct Key {
    pub midi: f32,
    pub hz: f32,
    modes: Vec<Ringing>,
    /// The rest of the sound, for each hammer speed: a byte of scale for each side
    /// in front of every 32 frames of 8-bit stereo.
    rest: [&'static [u8]; LAYERS],
}

pub struct Piano {
    keys: Vec<Key>,
    layers: usize,
}

impl Piano {
    pub fn load(data: &'static [u8]) -> Piano {
        let mut pos = 0;
        let f = |p: &mut usize| {
            *p += 4;
            f32::from_le_bytes(data[*p - 4..*p].try_into().unwrap())
        };
        let u = |p: &mut usize| {
            *p += 4;
            u32::from_le_bytes(data[*p - 4..*p].try_into().unwrap()) as usize
        };
        let (count, layers) = (u(&mut pos), u(&mut pos));
        let keys = (0..count)
            .map(|_| {
                let (midi, hz, n) = (f(&mut pos), f(&mut pos), u(&mut pos));
                let mut frames = [0; LAYERS];
                frames[..layers].iter_mut().for_each(|l| *l = u(&mut pos));
                let modes = (0..n)
                    .map(|_| {
                        let (hz, t60) = (f(&mut pos), f(&mut pos));
                        let gains = std::array::from_fn(|_| f(&mut pos));
                        let mut level = [0.0; LAYERS];
                        level[..layers].iter_mut().for_each(|l| *l = f(&mut pos));
                        Ringing { hz, t60, gains, level }
                    })
                    .collect();
                let rest = std::array::from_fn(|l| {
                    let size = frames[l] / CHUNK * (2 + 2 * CHUNK);
                    pos += size;
                    &data[pos - size..pos]
                });
                Key { midi, hz, modes, rest }
            })
            .collect();
        Piano { keys, layers }
    }

    fn nearest(&self, note: f32) -> &Key {
        self.keys.iter().min_by(|a, b| (a.midi - note).abs().total_cmp(&(b.midi - note).abs())).unwrap()
    }
}

macro_rules! pianos {
    ($($name:ident $file:literal)*) => {$(
        pub fn $name() -> &'static Piano {
            static P: OnceLock<Piano> = OnceLock::new();
            P.get_or_init(|| Piano::load(include_bytes!(concat!("../data/", $file))))
        }
    )*};
}

pianos! {
    grand "grand.bin"
    tack "tack.bin"
    recital "recital.bin"
    home "home.bin"
}

pub struct Blow {
    pub note: u8,
    /// The pitch the key should sound at.
    pub hz: f32,
    /// 0 is the softest hammer speed recorded, 1 the hardest.
    pub force: f32,
    pub gain: f32,
    pub sustain: f32,
    /// Extra detuning between the strings of a key, in cents.
    pub detune: f32,
    pub noise: f32,
    /// Left and right.
    pub pan: [f32; 2],
}

/// One sounding key.
#[derive(Clone)]
pub struct Ring {
    n: usize,
    live: usize,
    s: [[f32; MAX_RING]; 8],
    rest: [&'static [u8]; 2],
    mix: [f32; 2],
    pan: [f32; 2],
    at: f64,
    step: f64,
    fade: f32,
    fade_step: f32,
    ramp: f32,
    ramp_step: f32,
    wait: f32,
}

impl Default for Ring {
    fn default() -> Self {
        Ring { n: 0, live: 0, s: [[0.0; MAX_RING]; 8], rest: [&[]; 2], mix: [0.0; 2], pan: [1.0; 2], at: 0.0, step: 1.0, fade: 1.0, fade_step: 1.0, ramp: 1.0, ramp_step: 0.0, wait: 0.0 }
    }
}

fn frame(data: &[u8], i: usize) -> [f32; 2] {
    let c = i / CHUNK * (2 + 2 * CHUNK);
    let p = c + 2 + 2 * (i % CHUNK);
    if p + 1 >= data.len() {
        return [0.0; 2];
    }
    std::array::from_fn(|k| data[p + k] as i8 as f32 * SCALES.get_or_init(scales)[data[c + k] as usize])
}

static SCALES: OnceLock<[f32; 256]> = OnceLock::new();

fn scales() -> [f32; 256] {
    std::array::from_fn(|i| ((i as f32 - 200.0) / 8.0).exp2() / 127.0)
}

impl Ring {
    pub fn strike(&mut self, piano: &Piano, b: &Blow, sr: f32) {
        let key = piano.nearest(b.note as f32);
        let last = piano.layers - 1;
        let x = b.force * last as f32;
        let i = (x.max(0.0) as usize).min(last - 1);
        // Beyond what was recorded, carry on more carefully.
        let t = x - i as f32;
        let t = if t < 0.0 { t * 0.7 } else if t > 1.0 { 1.0 + (t - 1.0) * 0.5 } else { t };
        let pitch = b.hz / key.hz;
        self.n = 0;
        for (k, m) in key.modes.iter().enumerate() {
            let hz = m.hz * pitch * cents(b.detune * [0.5, -0.5, 0.1][k % 3]);
            if hz > sr * 0.45 || self.n == MAX_RING {
                continue;
            }
            // A partial that was hardly there at one speed should not run away at another.
            let slope = (m.level[i + 1] - m.level[i]).clamp(-12.0, 30.0);
            let level = if t < 0.0 { m.level[i] + slope * t } else if t > 1.0 { m.level[i + 1] + slope.min(12.0) * (t - 1.0) } else { m.level[i] + (m.level[i + 1] - m.level[i]) * t };
            let g = db(level) * b.gain;
            let w = std::f32::consts::TAU * hz / sr;
            let r = t60(m.t60 * b.sustain, sr);
            let v = [1.0, 0.0, r * w.cos(), r * w.sin(), m.gains[0] * g * b.pan[0], m.gains[1] * g * b.pan[0], m.gains[2] * g * b.pan[1], m.gains[3] * g * b.pan[1]];
            for (s, v) in self.s.iter_mut().zip(v) {
                s[self.n] = v;
            }
            self.n += 1;
        }
        self.live = self.n;
        for s in self.s.iter_mut() {
            s[self.n..].fill(0.0);
        }
        let t = t.clamp(0.0, 1.0);
        self.rest = [key.rest[i], key.rest[i + 1]];
        // The two are different blows, so they add as noise does.
        let (a, c) = ((1.0 - t).sqrt(), t.sqrt());
        let soft = if b.force < 0.0 { db(b.force * 12.0) } else { 1.0 };
        self.mix = [a * b.gain * b.noise * soft, c * b.gain * b.noise * soft];
        self.pan = b.pan;
        self.at = 0.0;
        self.step = pitch as f64 * 44_100.0 / sr as f64;
        self.fade = 1.0;
        self.fade_step = 1.0;
        self.ramp = 0.0;
        self.ramp_step = 1.0 / (sr * (0.0016 * (-(key.midi - 60.0) / 30.0).exp2()).clamp(0.0005, 0.004));
        self.wait = 0.0015 * sr;
    }

    pub fn is_empty(&self) -> bool {
        self.live == 0 && self.done()
    }

    fn done(&self) -> bool {
        self.fade < 1e-4 || self.at as usize >= self.rest[0].len().max(self.rest[1].len()) / (2 + 2 * CHUNK) * CHUNK
    }

    /// The damper falls.
    pub fn damp(&mut self, sr: f32, t: impl Fn(f32) -> f32) {
        for i in 0..self.live {
            let (c, s) = (self.s[2][i], self.s[3][i]);
            let w = s.atan2(c);
            let was = (c * c + s * s).sqrt();
            let r = t60(t(w * sr / std::f32::consts::TAU), sr).min(was);
            self.s[2][i] = r * w.cos();
            self.s[3][i] = r * w.sin();
        }
        self.fade_step = t60(0.15, sr);
    }

    /// Adds to `left` and `right`.
    pub fn render(&mut self, left: &mut [f32], right: &mut [f32]) {
        let len = left.len();
        let (mut sl, mut sr) = ([[0.0f32; LANES]; BLOCK], [[0.0f32; LANES]; BLOCK]);
        let mut start = 0;
        while start < self.live {
            let get = |k: usize| -> [f32; LANES] { self.s[k][start..start + LANES].try_into().unwrap() };
            let (mut re, mut im) = (get(0), get(1));
            let (cr, ci, la, lb, ra, rb) = (get(2), get(3), get(4), get(5), get(6), get(7));
            for (l, r) in sl[..len].iter_mut().zip(sr[..len].iter_mut()) {
                for k in 0..LANES {
                    l[k] += re[k] * la[k] - im[k] * lb[k];
                    r[k] += re[k] * ra[k] - im[k] * rb[k];
                    let a = re[k] * cr[k] - im[k] * ci[k];
                    im[k] = re[k] * ci[k] + im[k] * cr[k];
                    re[k] = a;
                }
            }
            self.s[0][start..start + LANES].copy_from_slice(&re);
            self.s[1][start..start + LANES].copy_from_slice(&im);
            start += LANES;
        }
        while self.live > 0 {
            let i = self.live - 1;
            let s = |k: usize| self.s[k][i];
            let g = s(4) * s(4) + s(5) * s(5) + s(6) * s(6) + s(7) * s(7);
            if (s(0) * s(0) + s(1) * s(1)) * g > 1e-12 {
                break;
            }
            self.s[0][i] = 0.0;
            self.s[1][i] = 0.0;
            self.live -= 1;
        }
        let rest = !self.done();
        for i in 0..len {
            let g = if self.ramp >= 1.0 {
                1.0
            } else {
                if self.wait > 0.0 {
                    self.wait -= 1.0;
                } else {
                    self.ramp = (self.ramp + self.ramp_step).min(1.0);
                }
                self.ramp * self.ramp * (3.0 - 2.0 * self.ramp)
            };
            let (mut l, mut r) = (sl[i].iter().sum::<f32>() * g, sr[i].iter().sum::<f32>() * g);
            if rest {
                let (p, f) = (self.at as usize, self.at.fract() as f32);
                for (data, m) in self.rest.iter().zip(self.mix) {
                    if m > 0.0 {
                        let (a, b) = (frame(data, p), frame(data, p + 1));
                        l += (a[0] + (b[0] - a[0]) * f) * m * self.fade * self.pan[0];
                        r += (a[1] + (b[1] - a[1]) * f) * m * self.fade * self.pan[1];
                    }
                }
                self.at += self.step;
                self.fade *= self.fade_step;
            }
            left[i] += l;
            right[i] += r;
        }
    }
}
