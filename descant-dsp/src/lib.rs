//! # descant-dsp
//!
//! Adds up to four harmony voices to whatever plays, chords included.
//!
//! An ordinary pitch shifter moves a whole chord by one interval, so a major
//! chord "a third up" leaves the key. Here each frame of the sound is split
//! into its partials, [`notes`] works out which notes they belong to, and
//! [`engine`] moves every note's partials by that note's own interval in the
//! chosen [`scale`]. C-E-G a third up becomes E-G-B.
//!
//! Everything is allocated in `new`; `process` never allocates or locks.

pub mod engine;
pub mod key;
pub mod notes;
pub mod scale;

pub use engine::{Engine, Settings, Speed, Voice, VOICES};
pub use scale::Scale;
