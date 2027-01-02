//! Where the microphones stand and what kind they are.
//!
//! The pianos were each recorded with one pair of microphones, so this is a model laid
//! over that pair: the tilt and range of each kind of microphone, and for each place the
//! balance of hammer and string, the spread of the keys, the first reflection off the lid
//! or floor, and how much of the room gets in. "As recorded" at no distance changes nothing.

use crate::common::*;
use crate::fx::Delay;

pub const KINDS: &[&str] = &["As recorded", "Clear condensers", "Soft ribbons", "Stage dynamics", "Old mono"];
pub const PLACES: &[&str] = &["As recorded", "Over hammers", "Player's seat", "Open lid", "Underneath"];

const CUT: usize = 0;
const LOW: usize = 1;
const MID: usize = 2;
const HIGH: usize = 3;
const WIDTH: usize = 4;
const BOUNCE: usize = 5;
const TIME: usize = 6;
const MID_HZ: usize = 7;
const LEVEL: usize = 8;
const N: usize = 9;

/// Low cut 0 to 1, lows, presence and top in dB, width, reflection, its delay in ms,
/// presence frequency as log2, level in dB.
type Shape = [f32; N];

const KIND: [Shape; 5] = [
    [0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 11.6, 0.0],
    [0.3, 0.0, 1.5, 3.5, 1.05, 0.0, 0.0, 12.3, 0.0],
    [0.0, 2.5, -2.0, -8.0, 0.9, 0.0, 0.0, 11.5, 0.0],
    [0.8, -1.0, 5.0, -7.0, 0.7, 0.0, 0.0, 12.0, 0.8],
    [1.0, -5.0, 5.0, -16.0, 0.0, 0.0, 0.0, 10.7, 1.5],
];

/// The same, without the frequency, to be added; width is multiplied.
const PLACE: [Shape; 5] = [
    [0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 3.0, 0.0, 0.0],
    [0.0, -1.0, 2.0, 2.5, 1.25, 0.0, 3.0, 0.0, 0.0],
    [0.0, 0.0, 0.5, -2.0, 1.0, 0.22, 2.3, 0.0, 0.0],
    [0.2, -1.5, 0.5, 0.5, 0.75, 0.35, 4.6, 0.0, 0.0],
    [0.0, 4.5, -4.0, -8.0, 0.7, 0.3, 1.4, 0.0, 0.5],
];

/// How much louder the hammers and keys are in each place.
const HAMMERS: [f32; 5] = [1.0, 2.0, 1.2, 0.8, 1.3];
/// How far the keys spread, low notes left; minus is seen from the audience.
const SPREAD: [f32; 5] = [0.0, 0.9, 0.75, -0.2, 0.4];

pub struct Mics {
    sr: f32,
    now: Shape,
    goal: Shape,
    started: bool,
    cut: [OnePole; 2],
    low: [OnePole; 2],
    mid: [Svf; 2],
    top: [OnePole; 4],
    wall: [OnePole; 2],
    past: [Delay; 2],
    pub hammers: f32,
    spread: f32,
    /// Added to the Room control.
    pub room: f32,
}

impl Mics {
    pub fn new(sr: f32) -> Self {
        let mut now = KIND[0];
        now[TIME] = 3.0;
        Mics {
            sr,
            now,
            goal: now,
            started: false,
            cut: [OnePole::new(95.0, sr); 2],
            low: [OnePole::new(220.0, sr); 2],
            mid: [Svf::new(3000.0, 0.8, sr); 2],
            top: [OnePole::new(5500.0, sr); 4],
            wall: [OnePole::new(5000.0, sr); 2],
            past: std::array::from_fn(|_| Delay::new((0.02 * sr) as usize)),
            hammers: 1.0,
            spread: 0.0,
            room: 0.0,
        }
    }

    /// Distance goes from 0, where the recording was made, to 10, across the room.
    pub fn set(&mut self, kind: usize, place: usize, distance: f32) {
        let (k, p, d) = (KIND[kind.min(4)], PLACE[place.min(4)], distance);
        for i in 0..N {
            self.goal[i] = k[i] + p[i];
        }
        self.goal[CUT] = self.goal[CUT].min(1.0);
        self.goal[WIDTH] = k[WIDTH] * p[WIDTH] * (1.0 - 0.06 * d);
        self.goal[LOW] -= 0.3 * d;
        self.goal[HIGH] -= 0.45 * d;
        self.goal[BOUNCE] += 0.025 * d;
        self.goal[TIME] += 0.5 * d;
        if !self.started {
            self.now = self.goal;
        }
        self.hammers = HAMMERS[place.min(4)] * (1.0 - 0.05 * d);
        self.spread = SPREAD[place.min(4)] * (1.0 - 0.07 * d);
        self.room = 0.5 * d;
    }

    /// Left and right gain of a key. The modelled pianos already lean the player's way.
    pub fn pan(&self, note: u8, modelled: bool) -> [f32; 2] {
        let x = ((note as f32 - 62.0) / 40.0).clamp(-1.0, 1.0) * self.spread * if modelled { 0.5 } else { 1.0 };
        [(1.0 - x).sqrt(), (1.0 + x).sqrt()]
    }

    pub fn run(&mut self, l: &mut [f32], r: &mut [f32]) {
        self.started = true;
        let a = 1.0 - (-(l.len() as f32) / (0.025 * self.sr)).exp();
        for (n, g) in self.now.iter_mut().zip(self.goal) {
            // Arrive, so that "As recorded" really is.
            *n = if (g - *n).abs() < 1e-4 { g } else { *n + (g - *n) * a };
        }
        let n = self.now;
        let hz = n[MID_HZ].exp2();
        self.mid.iter_mut().for_each(|m| m.set(hz, 0.8, self.sr));
        let (low, mid, high, level) = (db(n[LOW]) - 1.0, (db(n[MID]) - 1.0) / 0.8, db(n[HIGH] * 0.5) - 1.0, db(n[LEVEL]));
        // A single microphone hears one reflection, a pair hears two.
        let time = [n[TIME] * 0.001 * self.sr, n[TIME] * 0.001 * (1.0 + 0.27 * n[WIDTH].min(1.0)) * self.sr];
        for (l, r) in l.iter_mut().zip(r.iter_mut()) {
            let (m, s) = ((*l + *r) * 0.5, (*l - *r) * 0.5 * n[WIDTH]);
            let mut x = [m + s, m - s];
            if n[WIDTH] == 1.0 {
                x = [*l, *r];
            }
            let wall: [f32; 2] = std::array::from_fn(|c| self.wall[c].lp(self.past[c].tap(time[c])));
            for c in 0..2 {
                self.past[c].push(x[c]);
                let mut y = x[c] + wall[1 - c] * n[BOUNCE];
                y -= self.cut[c].lp(y) * n[CUT];
                y += self.low[c].lp(y) * low;
                y += self.mid[c].run(y).1 * mid;
                for t in &mut self.top[c * 2..c * 2 + 2] {
                    y += (y - t.lp(y)) * high;
                }
                x[c] = y * level;
            }
            [*l, *r] = x;
        }
    }
}
