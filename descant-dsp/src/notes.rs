//! Works out which notes sound in a frame, and which note each partial
//! belongs to.
//!
//! Every candidate note collects the partials that fit its harmonic series.
//! The strongest candidate is taken, its share is removed from the partials,
//! and the search repeats: several notes of a chord come out one by one.
//! A partial's octave does not matter to the harmony, only its note name
//! does, so octave mistakes here are harmless.

pub const LOW: usize = 24;
pub const HIGH: usize = 103;
const COUNT: usize = HIGH - LOW + 1;
const HARMONICS: usize = 14;
const MAX_NOTES: usize = 10;
/// Piano strings are a little stiff, so their upper partials run sharp.
const STIFFNESS: f32 = 0.0003;

/// One partial of the current frame.
#[derive(Clone, Copy, Debug, Default)]
pub struct Partial {
    /// In MIDI note numbers, with the fraction.
    pub pitch: f32,
    pub amp: f32,
    /// The note it belongs to; 0 for none.
    pub note: u8,
    /// A second note that has a good claim to it too; 0 for none. Notes of a
    /// chord share many overtones.
    pub other: u8,
    /// How much of it the second note gets, 0 to 0.5.
    pub share: f32,
    /// The note the same partial had a frame ago; 0 for none.
    pub before: u8,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Found {
    pub note: u8,
    pub strength: f32,
}

pub struct Finder {
    /// Semitones from a note up to its harmonic h+1.
    offset: [f32; HARMONICS],
    weight: [f32; HARMONICS],
    /// Which partial fits harmonic h of each note, plus one; 0 for none.
    fit: Vec<[u16; HARMONICS]>,
    left: Vec<f32>,
    steady: [f32; COUNT],
    found: [Found; MAX_NOTES],
    count: usize,
}

impl Finder {
    pub fn new(max_partials: usize) -> Finder {
        let mut offset = [0.0; HARMONICS];
        let mut weight = [0.0; HARMONICS];
        for h in 0..HARMONICS {
            let n = (h + 1) as f32;
            offset[h] = 12.0 * (n * (1.0 + STIFFNESS * n * n).sqrt()).log2();
            weight[h] = 0.82f32.powi(h as i32);
        }
        Finder { offset, weight, fit: vec![[0; HARMONICS]; COUNT], left: vec![0.0; max_partials], steady: [0.0; COUNT], found: Default::default(), count: 0 }
    }

    pub fn reset(&mut self) {
        self.steady = [0.0; COUNT];
        self.count = 0;
    }

    /// The notes of the last frame, strongest first.
    pub fn found(&self) -> &[Found] {
        &self.found[..self.count]
    }

    /// The highest note that is more than an overtone of the others.
    pub fn melody(&self) -> Option<u8> {
        let top = self.found().first()?.strength;
        self.found().iter().filter(|f| f.strength > 0.3 * top).map(|f| f.note).max()
    }

    pub fn run(&mut self, partials: &mut [Partial]) {
        self.count = 0;
        self.fit.iter_mut().for_each(|f| *f = [0; HARMONICS]);
        for (i, p) in partials.iter().enumerate() {
            // Compressed, so that quiet notes of a chord still count.
            self.left[i] = p.amp.max(0.0).powf(0.6);
            for h in 0..HARMONICS {
                let at = p.pitch - self.offset[h];
                let n = at.round();
                if n < LOW as f32 || n > HIGH as f32 || (at - n).abs() > 0.4 {
                    continue;
                }
                let slot = &mut self.fit[n as usize - LOW][h];
                if *slot == 0 || partials[*slot as usize - 1].amp < p.amp {
                    *slot = i as u16 + 1;
                }
            }
        }
        let mut first = 0.0;
        while self.count < MAX_NOTES {
            let mut best = (0.0, 0);
            for n in 0..COUNT {
                let s = self.salience(n) * if self.steady[n] > 0.5 { 1.2 } else { 1.0 };
                if s > best.0 {
                    best = (s, n);
                }
            }
            if self.count == 0 {
                first = best.0;
            }
            if best.0 <= 1e-6 || best.0 < 0.14 * first {
                break;
            }
            let n = best.1;
            self.found[self.count] = Found { note: (n + LOW) as u8, strength: best.0 };
            self.count += 1;
            for h in 0..HARMONICS {
                if self.fit[n][h] > 0 {
                    let take = self.expected(n, h);
                    self.left[self.fit[n][h] as usize - 1] -= take;
                }
            }
        }
        for n in 0..COUNT {
            let on = self.found().iter().any(|f| f.note as usize == n + LOW);
            self.steady[n] += ((on as u8 as f32) - self.steady[n]) * 0.3;
        }
        for p in partials.iter_mut() {
            (p.note, p.other, p.share) = self.owners(p);
        }
    }

    fn at(&self, n: usize, h: usize) -> f32 {
        match self.fit[n][h] {
            0 => 0.0,
            i => self.left[i as usize - 1].max(0.0),
        }
    }

    /// Harmonic h as loud as its neighbours suggest. What sticks out above
    /// them is likely another note's.
    fn expected(&self, n: usize, h: usize) -> f32 {
        let a = self.at(n, h);
        let up = if h + 1 < HARMONICS { self.at(n, h + 1) } else { a };
        let around = if h == 0 { a } else { (self.at(n, h - 1) + up) * 0.5 };
        a.min(1.3 * around + 0.05 * a)
    }

    fn salience(&self, n: usize) -> f32 {
        let a = [self.at(n, 0), self.at(n, 1), self.at(n, 2)];
        // Below about A2 the fundamental itself may be missing.
        let root = if n + LOW < 45 { a[0].max(a[1]) } else { a[0] };
        if root <= 0.0 {
            return 0.0;
        }
        let (mut sum, mut top) = (0.0, 0.0f32);
        for h in 0..HARMONICS {
            sum += self.weight[h] * self.expected(n, h);
            top = top.max(self.at(n, h));
        }
        sum * (root / (0.45 * top)).min(1.0)
    }

    fn owners(&self, p: &Partial) -> (u8, u8, f32) {
        let (mut best, mut next) = ((0.0, 0), (0.0, 0));
        for f in self.found() {
            // Which harmonic would it be? Checked past HARMONICS too.
            let base = p.pitch - f.note as f32;
            let h = 2f32.powf(base / 12.0);
            let h = (h / (1.0 + STIFFNESS * h * h).sqrt()).round();
            if !(1.0..=40.0).contains(&h) {
                continue;
            }
            let miss = (base - 12.0 * (h * (1.0 + STIFFNESS * h * h).sqrt()).log2()).abs();
            // High harmonics sit closer together than a semitone.
            let room = 0.5f32.min(7.0 / h);
            if miss > room {
                continue;
            }
            let keep = if f.note == p.before { 1.5 } else { 1.0 };
            let claim = f.strength * 0.8f32.powf(h - 1.0) * (1.0 - 0.6 * miss / room) * keep;
            if claim > best.0 {
                next = best;
                best = (claim, f.note);
            } else if claim > next.0 {
                next = (claim, f.note);
            }
        }
        if next.0 > 0.3 * best.0 {
            (best.1, next.1, next.0 / (best.0 + next.0))
        } else {
            (best.1, 0, 0.0)
        }
    }
}
