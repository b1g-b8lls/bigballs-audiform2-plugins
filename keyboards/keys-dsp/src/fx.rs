//! Effects that more than one instrument uses.

use crate::common::*;

/// Fractional delay line with linear interpolation.
#[derive(Clone)]
pub struct Delay {
    buf: Vec<f32>,
    mask: usize,
    pos: usize,
}

impl Delay {
    pub fn new(max_samples: usize) -> Self {
        let n = (max_samples + 4).next_power_of_two();
        Delay { buf: vec![0.0; n], mask: n - 1, pos: 0 }
    }
    #[inline]
    pub fn push(&mut self, x: f32) {
        self.pos = (self.pos + 1) & self.mask;
        self.buf[self.pos] = x;
    }
    /// 0 is the newest sample.
    #[inline]
    pub fn tap(&self, delay: f32) -> f32 {
        let d = delay.max(0.0);
        let i = d as usize;
        let f = d - i as f32;
        let a = self.buf[(self.pos.wrapping_sub(i)) & self.mask];
        let b = self.buf[(self.pos.wrapping_sub(i + 1)) & self.mask];
        a + (b - a) * f
    }
    #[inline]
    pub fn whole(&self, delay: usize) -> f32 {
        self.buf[self.pos.wrapping_sub(delay) & self.mask]
    }
}

/// Valve-like gain stage: asymmetric soft clipping at twice the sample rate.
#[derive(Clone)]
pub struct Drive {
    os: Twice,
    gain: Smooth,
    dc: OnePole,
}

impl Drive {
    pub fn new(sr: f32) -> Self {
        Drive { os: Twice::default(), gain: Smooth::new(1.0, 0.03, sr), dc: OnePole::new(12.0, sr) }
    }
    /// 0 to 10. Zero still leaves the stage's slight curve in.
    pub fn set(&mut self, amount: f32) {
        self.gain.set(db(amount * 3.2 - 6.0));
    }
    #[inline]
    pub fn run(&mut self, x: f32) -> f32 {
        let g = self.gain.next();
        let bias = 0.18f32;
        let f = |v: f32| (v * g + bias).tanh() - bias.tanh();
        let [a, b] = self.os.up(x);
        // Make-up: quiet signals come back up less as the drive rises.
        let y = self.os.down([f(a), f(b)]) / (g * 0.968).powf(0.72);
        self.dc.hp(y)
    }
}

/// Four-stage phaser of the kind often used on 1970s keyboards.
pub struct Phaser {
    z: [[f32; 4]; 2],
    fb: [f32; 2],
    phase: f32,
    rate: f32,
    mix: Smooth,
    sr: f32,
}

impl Phaser {
    pub fn new(sr: f32) -> Self {
        Phaser { z: [[0.0; 4]; 2], fb: [0.0; 2], phase: 0.0, rate: 0.3, mix: Smooth::new(0.0, 0.05, sr), sr }
    }
    /// `depth` 0 to 10, where 0 turns it off.
    pub fn set(&mut self, hz: f32, depth: f32) {
        self.rate = hz / self.sr;
        self.mix.set(depth / 10.0);
    }
    pub fn run(&mut self, l: &mut [f32], r: &mut [f32]) {
        self.phase = (self.phase + self.rate * l.len() as f32).fract();
        if self.mix.now < 1e-4 && self.mix.target() < 1e-4 {
            return;
        }
        for (ch, buf) in [l, r].into_iter().enumerate() {
            let mut mix = self.mix;
            let p = (self.phase + ch as f32 * 0.12).fract();
            let tri = 1.0 - (2.0 * p - 1.0).abs();
            let hz = 180.0 * (tri * 3.6).exp2();
            let t = (std::f32::consts::PI * hz / self.sr).tan();
            let a = (t - 1.0) / (t + 1.0);
            for x in buf.iter_mut() {
                let m = mix.next();
                let mut y = *x + self.fb[ch] * 0.45 * m;
                for z in self.z[ch].iter_mut() {
                    let o = a * y + *z;
                    *z = y - a * o + TINY;
                    y = o;
                }
                self.fb[ch] = y;
                *x = *x * (1.0 - 0.5 * m) + y * 0.5 * m;
            }
            if ch == 1 {
                self.mix = mix;
            }
        }
    }
}

/// A small live room: eight delay lines mixed through a Hadamard matrix.
pub struct Room {
    lines: [Delay; 8],
    len: [usize; 8],
    damp: [OnePole; 8],
    gain: [f32; 8],
    pre: Delay,
    pre_len: usize,
    low: OnePole,
    mix: Smooth,
    idle: bool,
}

impl Room {
    pub fn new(sr: f32, seconds: f32) -> Self {
        let ms = [23.1, 27.7, 31.9, 36.7, 41.3, 46.1, 52.7, 59.3];
        let len = ms.map(|m: f32| (m * 0.001 * sr) as usize);
        Room {
            lines: len.map(Delay::new),
            len,
            damp: [OnePole::new(4200.0, sr); 8],
            gain: len.map(|n| t60(seconds, sr).powi(n as i32)),
            pre: Delay::new((0.02 * sr) as usize),
            pre_len: (0.011 * sr) as usize,
            low: OnePole::new(140.0, sr),
            mix: Smooth::new(0.0, 0.05, sr),
            idle: true,
        }
    }
    /// 0 to 10
    pub fn set(&mut self, amount: f32) {
        self.mix.set(amount * amount * 0.01);
        if amount > 0.0 {
            self.idle = false;
        }
    }
    pub fn run(&mut self, l: &mut [f32], r: &mut [f32]) {
        if self.idle {
            return;
        }
        for (l, r) in l.iter_mut().zip(r.iter_mut()) {
            let m = self.mix.next();
            self.pre.push(self.low.hp((*l + *r) * 0.5));
            let x = self.pre.whole(self.pre_len) * 0.35;
            let mut v = [0.0f32; 8];
            for i in 0..8 {
                v[i] = self.damp[i].lp(self.lines[i].whole(self.len[i])) * self.gain[i];
            }
            let wet_l = v[0] - v[2] + v[4] - v[6];
            let wet_r = v[1] - v[3] + v[5] - v[7];
            for step in [1, 2, 4] {
                let mut i = 0;
                while i < 8 {
                    for j in i..i + step {
                        let (a, b) = (v[j], v[j + step]);
                        v[j] = a + b;
                        v[j + step] = a - b;
                    }
                    i += step * 2;
                }
            }
            for i in 0..8 {
                let sign = if i % 3 == 0 { -1.0 } else { 1.0 };
                self.lines[i].push(v[i] * 0.353_553_4 + x * sign + TINY);
            }
            *l += wet_l * m * 1.6;
            *r += wet_r * m * 1.6;
        }
    }
}
