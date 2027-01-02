//! The harmony voices.
//!
//! Frame by frame (a windowed Fourier transform), the region of the spectrum
//! around each partial is moved to its new pitch and turned in phase by the
//! distance it has travelled since the note began, after Laroche and Dolson's
//! 1999 method. Measuring from the note's attack keeps the attack sharp.

use std::f32::consts::{PI, TAU};
use std::sync::Arc;

use rustfft::{num_complex::Complex32, Fft, FftPlanner};

use crate::key::KeyFinder;
use crate::notes::{Finder, Partial};
use crate::scale::Scale;

pub const VOICES: usize = 4;
pub const DELAY_MAX_MS: f32 = 60.0;
const OVERLAP: usize = 8;
const MAX_PARTIALS: usize = 400;
const BANDS: usize = 28;
/// Input is watched for attacks in pieces this long.
const PIECE: usize = 64;
/// Notes weaker than this, next to the strongest, are not reported.
const SHOWN: f32 = 0.25;
/// Seconds a note takes to settle before it is reported.
const SETTLE: f32 = 0.07;
const ZERO: Complex32 = Complex32::new(0.0, 0.0);

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Voice {
    pub on: bool,
    /// Scale steps from the played note: 2 is a third up, -7 an octave down.
    pub steps: i32,
    pub level_db: f32,
    /// -1 left, 1 right.
    pub pan: f32,
    pub cents: f32,
    pub delay_ms: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Speed {
    /// Half the delay, for playing live; low chords are less clear.
    Live,
    Studio,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Settings {
    /// 0 is C.
    pub key: i32,
    pub scale: Scale,
    /// Harmonise only the highest note.
    pub melody: bool,
    /// Notes below this MIDI note get no harmony.
    pub lowest: f32,
    pub voices: [Voice; VOICES],
    /// 0..1: how far the harmonies keep the source's own tone colour.
    pub body: f32,
    /// -1 dark, 1 bright.
    pub tone: f32,
    /// 0..1: how far the voices wander in pitch, like singers.
    pub drift: f32,
    pub dry_db: f32,
    pub harmony_db: f32,
    pub output_db: f32,
    pub speed: Speed,
    pub bypass: bool,
}

impl Default for Settings {
    fn default() -> Self {
        let v = |on, steps, level_db, pan| Voice { on, steps, level_db, pan, cents: 0.0, delay_ms: 0.0 };
        Settings {
            key: 0,
            scale: Scale::Major,
            melody: false,
            lowest: 48.0,
            voices: [v(true, 2, -5.0, -0.35), v(false, 4, -6.0, 0.35), v(false, -3, -6.0, -0.7), v(false, 7, -9.0, 0.7)],
            body: 0.5,
            tone: 0.0,
            drift: 0.15,
            dry_db: 0.0,
            harmony_db: 0.0,
            output_db: 0.0,
            speed: Speed::Studio,
            bypass: false,
        }
    }
}

fn gain(db: f32) -> f32 {
    10f32.powf(db / 20.0)
}

/// One partial as it was a frame ago, so that its phase carries on.
#[derive(Clone, Copy, Default)]
struct Track {
    bin: f32,
    amp: f32,
    parts: [Part; 2],
}

/// The share of a partial that moves with one note.
#[derive(Clone, Copy, Default)]
struct Part {
    /// 0: this part stays silent.
    note: u8,
    share: f32,
    turn: [f32; VOICES],
    /// Phase gained per sample, per voice.
    rate: [f32; VOICES],
}

/// What the panel shows.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Heard {
    /// Bit n is MIDI note n.
    pub input: u128,
    pub voices: [u128; VOICES],
}

/// Everything that depends on the window length.
struct Frame {
    n: usize,
    hop: usize,
    size: usize,
    window: Vec<f32>,
    fft: Arc<dyn Fft<f32>>,
    ifft: Arc<dyn Fft<f32>>,
}

impl Frame {
    fn new(planner: &mut FftPlanner<f32>, n: usize) -> Frame {
        let size = n * 2;
        let window = (0..n).map(|i| 0.5 - 0.5 * (TAU * i as f32 / n as f32).cos()).collect();
        Frame { n, hop: n / OVERLAP, size, window, fft: planner.plan_fft_forward(size), ifft: planner.plan_fft_inverse(size) }
    }
}

pub struct Engine {
    rate: f32,
    set: Settings,
    frames: [Frame; 2],
    /// Input and output rings, a power of two long.
    mask: usize,
    input: Vec<[f32; 2]>,
    wet: Vec<[f32; 2]>,
    /// Samples taken in so far.
    now: u64,
    buf: Vec<Complex32>,
    left: Vec<Complex32>,
    right: Vec<Complex32>,
    power: Vec<f32>,
    out: Vec<Complex32>,
    scratch: Vec<Complex32>,
    finder: Finder,
    partials: Vec<Partial>,
    bins: Vec<usize>,
    tracks: Vec<Track>,
    last: Vec<Track>,
    edges: Vec<usize>,
    bands: [f32; BANDS],
    key: KeyFinder,
    heard: Heard,
    /// How long each note has lasted, 0 to 1, so that a flicker is not shown.
    held: [[f32; 128]; VOICES + 1],
    shown: Heard,
    /// Attack watch: energy of the current piece, its running average, and
    /// when the last attack came.
    piece: f32,
    floor: f32,
    prev: f32,
    attack: Option<u64>,
    wander: [[f32; 2]; VOICES],
    dry: f32,
    wet_gain: f32,
}

impl Engine {
    pub fn new(rate: f32, set: Settings) -> Engine {
        let mut n = 4096;
        while rate > 50_000.0 * (n / 4096) as f32 {
            n *= 2;
        }
        let mut planner = FftPlanner::new();
        let frames = [Frame::new(&mut planner, n / 2), Frame::new(&mut planner, n)];
        let size = n * 2;
        let ring = (size + (DELAY_MAX_MS * 0.001 * rate) as usize + n).next_power_of_two();
        let scratch = frames.iter().map(|f| f.fft.get_inplace_scratch_len().max(f.ifft.get_inplace_scratch_len())).max().unwrap_or(0);
        Engine {
            rate,
            set,
            frames,
            mask: ring - 1,
            input: vec![[0.0; 2]; ring],
            wet: vec![[0.0; 2]; ring],
            now: 0,
            buf: vec![ZERO; size],
            left: vec![ZERO; n + 1],
            right: vec![ZERO; n + 1],
            power: vec![0.0; n + 1],
            out: vec![ZERO; size],
            scratch: vec![ZERO; scratch],
            finder: Finder::new(MAX_PARTIALS),
            partials: Vec::with_capacity(MAX_PARTIALS),
            bins: Vec::with_capacity(MAX_PARTIALS),
            tracks: Vec::with_capacity(MAX_PARTIALS),
            last: Vec::with_capacity(MAX_PARTIALS),
            edges: Vec::with_capacity(MAX_PARTIALS + 1),
            bands: [0.0; BANDS],
            key: KeyFinder::default(),
            heard: Heard::default(),
            held: [[0.0; 128]; VOICES + 1],
            shown: Heard::default(),
            piece: 0.0,
            floor: 0.0,
            prev: 0.0,
            attack: None,
            wander: std::array::from_fn(|v| [v as f32 * 1.7, v as f32 * 2.9 + 1.0]),
            dry: if set.bypass { 1.0 } else { gain(set.dry_db + set.output_db) },
            wet_gain: if set.bypass { 0.0 } else { gain(set.harmony_db + set.output_db) },
        }
    }

    pub fn set(&mut self, set: Settings) {
        let reset = set.speed != self.set.speed;
        self.set = set;
        if reset {
            self.reset();
        }
    }

    pub fn reset(&mut self) {
        self.input.fill([0.0; 2]);
        self.wet.fill([0.0; 2]);
        self.now = 0;
        self.last.clear();
        self.finder.reset();
        self.key.reset();
        self.heard = Heard::default();
        self.shown = Heard::default();
        self.held = [[0.0; 128]; VOICES + 1];
        (self.piece, self.floor, self.prev, self.attack) = (0.0, 0.0, 0.0, None);
    }

    fn frame(&self) -> &Frame {
        &self.frames[(self.set.speed == Speed::Studio) as usize]
    }

    /// In samples; the dry sound is delayed by the same.
    pub fn latency(&self) -> usize {
        self.frame().n
    }

    /// The notes that have lasted long enough to be worth showing.
    pub fn heard(&self) -> Heard {
        self.shown
    }

    fn steady(&mut self) {
        let step = 1.0 - (-(self.frame().hop as f32) / (SETTLE * self.rate)).exp();
        let Heard { input, voices } = self.heard;
        let [a, b, c, d] = voices;
        for (i, now) in [input, a, b, c, d].into_iter().enumerate() {
            let mask = if i == 0 { &mut self.shown.input } else { &mut self.shown.voices[i - 1] };
            for (n, h) in self.held[i].iter_mut().enumerate() {
                *h += ((now >> n & 1) as f32 - *h) * step;
                if *h > 0.65 {
                    *mask |= 1 << n;
                } else if *h < 0.25 {
                    *mask &= !(1 << n);
                }
            }
        }
    }

    /// See [`KeyFinder::best`].
    pub fn likely_key(&self) -> Option<u32> {
        self.key.best()
    }

    pub fn process(&mut self, l: &mut [f32], r: &mut [f32]) {
        let (n, hop) = (self.frame().n, self.frame().hop);
        let s = self.set;
        let (dry, wet) = if s.bypass { (1.0, 0.0) } else { (gain(s.dry_db + s.output_db), gain(s.harmony_db + s.output_db)) };
        let glide = 1.0 - (-1.0 / (0.01 * self.rate)).exp();
        for (l, r) in l.iter_mut().zip(r.iter_mut()) {
            let at = self.now as usize & self.mask;
            // A bad sample must not stay in the rings for good.
            let x = [if l.is_finite() { *l } else { 0.0 }, if r.is_finite() { *r } else { 0.0 }];
            self.input[at] = x;
            self.watch(x[0] + x[1]);
            self.dry += (dry - self.dry) * glide;
            self.wet_gain += (wet - self.wet_gain) * glide;
            let d = self.input[(self.now as usize).wrapping_sub(n) & self.mask];
            let w = std::mem::take(&mut self.wet[at]);
            *l = d[0] * self.dry + w[0] * self.wet_gain;
            *r = d[1] * self.dry + w[1] * self.wet_gain;
            self.now += 1;
            if self.now.is_multiple_of(hop as u64) {
                self.analyse();
                self.steady();
            }
        }
    }

    /// Notices attacks: a piece much louder than the ones before it.
    fn watch(&mut self, x: f32) {
        // The difference favours the click of an attack over ringing bass.
        let d = x - self.prev;
        self.prev = x;
        self.piece += d * d;
        if (self.now + 1).is_multiple_of(PIECE as u64) {
            let e = self.piece / PIECE as f32;
            self.piece = 0.0;
            let clear = self.attack.is_none_or(|a| self.now - a > (0.05 * self.rate) as u64);
            if e > 4.0 * self.floor + 1e-9 && clear {
                self.attack = Some(self.now + 1 - PIECE as u64);
            }
            self.floor += (e - self.floor) * if e > self.floor { 0.3 } else { 0.08 };
        }
    }

    fn analyse(&mut self) {
        let f = &self.frames[(self.set.speed == Speed::Studio) as usize];
        let (n, size, hop) = (f.n, f.size, f.hop);
        let half = size / 2;
        self.heard = Heard::default();
        if self.now < n as u64 {
            return;
        }
        // Left and right as one complex signal, centred on index 0.
        let from = self.now as usize - n;
        self.buf[..size].fill(ZERO);
        let mut loud = 0.0f32;
        for i in 0..n {
            let [l, r] = self.input[(from + i) & self.mask];
            loud = loud.max(l.abs()).max(r.abs());
            self.buf[(i + size - n / 2) % size] = Complex32::new(l, r) * f.window[i];
        }
        let any = self.set.voices.iter().any(|v| v.on);
        if loud < 1e-6 {
            self.last.clear();
            self.key.add(&[0.0; 12], hop as f32 / self.rate);
            return;
        }
        f.fft.process_with_scratch(&mut self.buf[..size], &mut self.scratch);
        for k in 0..=half {
            let (a, b) = (self.buf[k % size], self.buf[(size - k) % size].conj());
            self.left[k] = (a + b) * 0.5;
            let d = (a - b) * 0.5;
            self.right[k] = Complex32::new(d.im, -d.re);
            self.power[k] = self.left[k].norm_sqr() + self.right[k].norm_sqr();
        }
        let hz = self.rate / size as f32;
        self.find_partials(half, hz);
        for i in 0..self.partials.len() {
            let bin = self.tracks[i].bin;
            self.partials[i].before = nearest(&self.last, bin).map_or(0, |t| t.parts[0].note);
        }
        self.finder.run(&mut self.partials);
        let mut chroma = [0.0; 12];
        let strongest = self.finder.found().first().map_or(0.0, |f| f.strength);
        for f in self.finder.found() {
            if f.strength > SHOWN * strongest {
                self.heard.input |= 1 << f.note;
            }
            chroma[f.note as usize % 12] += f.strength;
        }
        self.key.add(&chroma, hop as f32 / self.rate);
        if !any || self.set.bypass {
            self.last.clear();
            return;
        }
        self.measure_colour(half, hz);
        self.place(n, hop);
        for v in 0..VOICES {
            if self.set.voices[v].on {
                self.render(v, half, hz);
            }
        }
        std::mem::swap(&mut self.tracks, &mut self.last);
    }

    fn find_partials(&mut self, half: usize, hz: f32) {
        self.partials.clear();
        self.tracks.clear();
        self.bins.clear();
        self.edges.clear();
        let p = &self.power;
        let top = p[2..half - 2].iter().cloned().fold(0.0, f32::max);
        let floor = (top * 1e-8).max(1e-12);
        for k in 3..half - 3 {
            let c = p[k];
            if c < floor || c <= p[k - 1] || c < p[k + 1] || c <= p[k - 2] || c < p[k + 2] {
                continue;
            }
            // The window puts weak bumps beside every strong partial. They
            // belong to it, and move with it.
            let bump = [(6, 500.0), (8, 5e3), (10, 3e4), (14, 1.6e5)]
                .iter()
                .any(|&(d, ratio)| p[k.saturating_sub(d)..(k + d + 1).min(half)].iter().any(|&q| q > ratio * c));
            if bump || self.bins.len() == MAX_PARTIALS {
                continue;
            }
            let (a, b, d) = (p[k - 1].max(1e-30).ln(), c.ln(), p[k + 1].max(1e-30).ln());
            let bin = k as f32 + (0.5 * (a - d) / (a - 2.0 * b + d).min(-1e-9)).clamp(-0.5, 0.5);
            let amp = c.sqrt();
            self.bins.push(k);
            self.partials.push(Partial { pitch: 69.0 + 12.0 * (bin * hz / 440.0).log2(), amp, ..Default::default() });
            self.tracks.push(Track { bin, amp, ..Default::default() });
        }
        // Regions meet at the quietest bin between two partials.
        self.edges.push(0);
        for w in self.bins.windows(2) {
            let low = (w[0]..w[1]).min_by(|a, b| p[*a].total_cmp(&p[*b])).unwrap_or(w[0]);
            self.edges.push(low + 1);
        }
        self.edges.push(half);
    }

    /// Average loudness in half-octave bands: the tone colour.
    fn measure_colour(&mut self, half: usize, hz: f32) {
        let mut sum = [0.0f32; BANDS];
        let mut count = [0.0f32; BANDS];
        for (k, p) in self.power[..half].iter().enumerate().skip(1) {
            let b = band(k as f32 * hz).round() as usize;
            sum[b] += p;
            count[b] += 1.0;
        }
        let mut raw = [0.0f32; BANDS];
        for b in 0..BANDS {
            raw[b] = sum[b] / count[b].max(1.0);
        }
        for b in 0..BANDS {
            let (a, c) = (raw[b.saturating_sub(1)], raw[(b + 1).min(BANDS - 1)]);
            self.bands[b] = (0.25 * a + 0.5 * raw[b] + 0.25 * c + 1e-12).ln();
        }
    }

    /// Chooses each partial's new pitch and phase in every voice.
    fn place(&mut self, n: usize, hop: usize) {
        let s = self.set;
        let melody = self.finder.melody();
        let centre = self.now - n as u64 / 2;
        // An attack inside this frame, in samples before its centre.
        let since = self.attack.map(|a| centre as f32 - a as f32).filter(|d| d.abs() < n as f32 * 0.5);
        // Partials with no note of their own (hammer noise) follow the
        // strongest note.
        let lead = self.finder.found().iter().map(|f| f.note).find(|m| *m as f32 >= s.lowest - 0.5);
        let bin_rate = TAU / (2 * n) as f32;
        let mut cents = [0.0f32; VOICES];
        for (v, c) in cents.iter_mut().enumerate() {
            // Two slow sines that never line up sound like a player's drift.
            let w = &mut self.wander[v];
            let t = hop as f32 / self.rate;
            w[0] = (w[0] + t * TAU * (0.31 + 0.07 * v as f32)) % TAU;
            w[1] = (w[1] + t * TAU * (0.83 + 0.11 * v as f32)) % TAU;
            *c = s.voices[v].cents + 14.0 * s.drift * (0.65 * w[0].sin() + 0.35 * w[1].sin());
        }
        let wanted = |m: u8| m > 0 && m as f32 >= s.lowest - 0.5 && (!s.melody || Some(m) == melody);
        for (t, p) in self.tracks.iter_mut().zip(&self.partials) {
            let before = nearest(&self.last, t.bin);
            let fresh = before.is_none_or(|b| t.amp > 1.7 * b.amp);
            let first = if p.note == 0 && !s.melody { lead.unwrap_or(0) } else { p.note };
            for (k, (m, share)) in [(first, 1.0 - p.share), (p.other, p.share)].into_iter().enumerate() {
                let part = &mut t.parts[k];
                *part = Part::default();
                if !wanted(m) {
                    continue;
                }
                (part.note, part.share) = (m, share);
                // The same note's part a frame ago, or else whatever was there.
                let was = before.and_then(|b| b.parts.iter().find(|q| q.note == m).or(b.parts.iter().find(|q| q.note > 0)));
                for v in 0..VOICES {
                    let semis = s.scale.shift(s.key, m as i32, s.voices[v].steps) as f32 + cents[v] * 0.01;
                    let rate = (2f32.powf(semis / 12.0) - 1.0) * t.bin * bin_rate;
                    part.rate[v] = rate;
                    part.turn[v] = match (was, since) {
                        (_, Some(d)) if fresh => rate * d,
                        (Some(q), _) => q.turn[v] + 0.5 * (q.rate[v] + rate) * hop as f32,
                        (_, Some(d)) => rate * d,
                        _ => 0.0,
                    } % TAU;
                    let to = m as i32 + semis.round() as i32;
                    if s.voices[v].on && self.heard.input >> m & 1 == 1 && (0..128).contains(&to) {
                        self.heard.voices[v] |= 1 << to;
                    }
                }
            }
        }
    }

    fn render(&mut self, v: usize, half: usize, hz: f32) {
        let s = self.set;
        let voice = s.voices[v];
        let size = half * 2;
        let n = half;
        let bin_rate = TAU / size as f32;
        self.out[..size].fill(ZERO);
        for (i, t, part) in self.tracks.iter().enumerate().flat_map(|(i, t)| t.parts.iter().map(move |p| (i, t, p))) {
            if part.note == 0 {
                continue;
            }
            let rate = part.rate[v];
            let move_by = rate / bin_rate;
            let to = (t.bin + move_by) * hz;
            if to < 20.0 || to > 0.48 * self.rate {
                continue;
            }
            let colour = self.colour(to) - self.colour(t.bin * hz);
            let db = (0.5 * 8.686 * s.body * colour).clamp(-15.0, 12.0) + (4.0 * s.tone * (to / 600.0).log2()).clamp(-24.0, 12.0);
            let (sin, cos) = part.turn[v].sin_cos();
            let g = Complex32::new(cos, sin) * (gain(db) * part.share);
            let shift = move_by.round() as isize;
            let lo = (self.edges[i] as isize).max(1 - shift);
            let hi = (self.edges[i + 1] as isize).min(half as isize - shift);
            for k in lo..hi {
                let to = (k + shift) as usize;
                // Left plus i times right: one inverse transform does both.
                let (l, r) = (self.left[k as usize] * g, self.right[k as usize] * g);
                self.out[to] += Complex32::new(l.re - r.im, l.im + r.re);
                self.out[size - to] += Complex32::new(l.re + r.im, r.re - l.im);
            }
        }
        let f = &self.frames[(s.speed == Speed::Studio) as usize];
        f.ifft.process_with_scratch(&mut self.out[..size], &mut self.scratch);
        // Hann squared at this overlap sums to 3/8 of the overlap.
        let scale = gain(voice.level_db) / (size as f32 * 0.375 * OVERLAP as f32);
        let a = (voice.pan.clamp(-1.0, 1.0) + 1.0) * PI * 0.25;
        let (gl, gr) = (a.cos() * std::f32::consts::SQRT_2 * scale, a.sin() * std::f32::consts::SQRT_2 * scale);
        let side = 1.0 - voice.pan.abs();
        // The ring reads position `now` next, which is input time now - n.
        let start = self.now as usize + (voice.delay_ms.clamp(0.0, DELAY_MAX_MS) * 0.001 * self.rate) as usize;
        for i in 0..n {
            let y = self.out[(i + size - n / 2) % size] * f.window[i];
            let (mid, diff) = ((y.re + y.im) * 0.5, (y.re - y.im) * 0.5 * side);
            let w = &mut self.wet[(start + i) & self.mask];
            w[0] += (mid + diff) * gl;
            w[1] += (mid - diff) * gr;
        }
    }

    fn colour(&self, hz: f32) -> f32 {
        let b = band(hz);
        let i = (b as usize).min(BANDS - 2);
        self.bands[i] + (self.bands[i + 1] - self.bands[i]) * (b - i as f32)
    }
}

fn band(hz: f32) -> f32 {
    (2.5 * (hz / 40.0).max(1.0).log2()).min((BANDS - 1) as f32)
}

/// The partial of the last frame closest to `bin`, when close enough to be
/// the same one. `tracks` is in order of pitch.
fn nearest(tracks: &[Track], bin: f32) -> Option<&Track> {
    let i = tracks.partition_point(|t| t.bin < bin);
    let near = |t: &&Track| (t.bin - bin).abs();
    let (a, b) = (i.checked_sub(1).and_then(|i| tracks.get(i)), tracks.get(i));
    a.into_iter().chain(b).min_by(|x, y| near(x).total_cmp(&near(y))).filter(|t| near(t) < 2.5)
}
