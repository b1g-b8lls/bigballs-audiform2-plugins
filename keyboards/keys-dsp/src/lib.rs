//! Five vintage keyboard engines. Nothing in here knows about VST3: a plugin,
//! a test or an offline renderer drives an [`Engine`] the same way.

pub mod clav;
pub mod common;
pub mod fx;
pub mod grand;
pub mod measured;
pub mod mics;
pub mod modal;
pub mod mono;
pub mod organ;
pub mod spec;
pub mod strings;

pub use spec::{Info, Kind, Preset, Spec};

/// The longest run of samples an engine renders in one go.
pub const BLOCK: usize = 32;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Control {
    /// Sustain pedal (MIDI CC 64).
    Pedal(bool),
    /// Modulation wheel, 0 to 1 (MIDI CC 1).
    Wheel(f32),
    /// Pitch wheel, -1 to 1.
    Bend(f32),
    /// Expression or volume pedal, 0 to 1 (MIDI CC 11).
    Expression(f32),
    /// Let go of every key.
    AllOff,
}

pub trait Engine: Send + 'static {
    const INFO: &'static Info;
    /// May allocate and take a while. Everything after this is real-time safe.
    fn new(sample_rate: f32) -> Self;
    /// Takes the current value of every parameter, in the order of `INFO.params`.
    fn set_params(&mut self, values: &[f32]);
    fn note_on(&mut self, note: u8, velocity: f32);
    fn note_off(&mut self, note: u8);
    fn control(&mut self, control: Control);
    /// Lets go of every key and drops what still rings, after a jump in the song.
    fn cut(&mut self) {
        self.control(Control::AllOff);
    }
    /// Overwrites both slices, which are equally long and at most [`BLOCK`] samples.
    fn render(&mut self, left: &mut [f32], right: &mut [f32]);
}
