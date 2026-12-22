//! # cutroom-dsp
//!
//! The DSP stages of Cutroom, a cut-to-disc mastering chain voiced after
//! two mid-1960s studio systems. Four stages run in a fixed order:
//!
//! 1. [`tape::Tape`]: master tape replay.
//! 2. [`eq::ProgramEq`]: passive program EQ with valve make-up.
//! 3. A valve limiter: [`limiter::VariMu`] or [`limiter::CuttingLimiter`].
//! 4. [`space::Space`]: mid-side width above a crossover (neutral by default).
//! 5. [`cut::CuttingStage`]: RIAA-path HF limiting, elliptical bass, playback.
//!
//! [`chain::Chain`] wires them up with a [`chain::Voicing`]. Everything is
//! allocated in `new`; `tick` never allocates, locks or blocks, so the
//! stages can run on AudiForm 2's audio thread as they are.

pub mod biquad;
pub mod chain;
pub mod ambit;
pub mod chamber;
pub mod cut;
pub mod eq;
pub mod limiter;
pub mod oversample;
pub mod space;
pub mod tape;
pub mod wav;

pub use chain::{Chain, ChainSettings, Voicing};

/// A small deterministic noise source (xorshift64*), uniform in -1..1.
#[derive(Clone, Copy, Debug)]
pub struct Noise(u64);

impl Noise {
    pub fn new(seed: u64) -> Noise {
        Noise(seed.max(1))
    }

    #[inline]
    pub fn sample(&mut self) -> f64 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        let v = x.wrapping_mul(0x2545_f491_4f6c_dd1d) >> 11;
        v as f64 / (1u64 << 52) as f64 - 1.0
    }
}
