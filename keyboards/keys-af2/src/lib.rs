//! Wraps any [`Engine`] as a native AudiForm 2 instrument. Each plug-in crate only
//! supplies an [`Instrument`]: which engine, its name, and the panel it shares with
//! the VST3 version.

mod face;
mod gfx;
#[path = "../../face/layout.rs"]
pub mod layout;
#[path = "../../face/paint.rs"]
mod paint;

pub use af2_plugin;
pub use af2_plugin::editor::Color32 as Color;
pub use face::{travel_of, value_at};
pub use keys_dsp;
pub use layout::Panel;

/// What a file that describes a panel needs.
pub mod panel_kit {
    pub use crate::layout::{rgb, Group, Item, Look::*, Panel, Theme};
    pub use crate::Color;
}

use af2_plugin::{Context, EventKind, Info, Layout, NoteEvent, Param, Plugin, Tail};
use keys_dsp::{Control, Engine, Kind, Spec, BLOCK};
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::sync::Arc;

pub trait Instrument: Send + Sync + 'static {
    type Engine: Engine;
    /// Sessions find the plug-in by this, so it can never change.
    const ID: &'static str;
    const NAME: &'static str;
    const PANEL: &'static Panel;
}

/// One bit for each key, passed between the panel and the sound without locks.
#[derive(Default)]
pub struct Bits([AtomicU64; 2]);

impl Bits {
    pub fn get(&self) -> u128 {
        self.0[0].load(Ordering::Relaxed) as u128 | (self.0[1].load(Ordering::Relaxed) as u128) << 64
    }
    pub fn put(&self, v: u128) {
        self.0[0].store(v as u64, Ordering::Relaxed);
        self.0[1].store((v >> 64) as u64, Ordering::Relaxed);
    }
}

#[derive(Default)]
pub struct Shared {
    /// Keys pressed with the mouse.
    pub clicked: Bits,
    /// Keys sounding: played by hand, and by the track.
    pub lit: [Bits; 2],
    /// Counts up while that engine is being run.
    pub beat: [AtomicU32; 2],
}

/// An engine and the keys it holds.
struct Hands<E> {
    engine: E,
    midi: u128,
    mouse: u128,
}

impl<E: Engine> Hands<E> {
    fn new(rate: f32) -> Self {
        Hands { engine: E::new(rate), midi: 0, mouse: 0 }
    }

    fn click(&mut self, want: u128) {
        let changed = want ^ self.mouse;
        for n in (0..128u8).filter(|n| changed >> n & 1 == 1) {
            if want >> n & 1 == 1 {
                self.engine.note_on(n, 0.75);
            } else {
                self.engine.note_off(n);
            }
        }
        self.mouse = want;
    }

    fn note(&mut self, e: NoteEvent) {
        match e {
            NoteEvent::On { pitch, velocity, .. } if pitch < 128 => {
                self.engine.note_on(pitch, velocity);
                self.midi |= 1 << pitch;
            }
            NoteEvent::Off { pitch, .. } if pitch < 128 => {
                self.engine.note_off(pitch);
                self.midi &= !(1 << pitch);
            }
            NoteEvent::Control { controller, value, .. } => match controller {
                1 => self.engine.control(Control::Wheel(value)),
                11 => self.engine.control(Control::Expression(value)),
                64 => self.engine.control(Control::Pedal(value >= 0.5)),
                120 | 123 => {
                    self.engine.control(Control::AllOff);
                    self.midi = 0;
                }
                129 => self.engine.control(Control::Bend(value * 2.0 - 1.0)),
                _ => {}
            },
            _ => {}
        }
    }
}

/// AudiForm 2 runs one copy of an instrument both for the notes on its track and for
/// the keys played live on it, each in its own call. One engine would then move through
/// time twice as fast while both go on, so there are two: one for the track, which is
/// called with the song playing, and one for the hands, which never is.
struct Two<E> {
    hands: Hands<E>,
    track: Hands<E>,
}

pub struct Native<I: Instrument> {
    shared: Arc<Shared>,
    values: Vec<f32>,
    rate: f32,
    two: Option<Box<Two<I::Engine>>>,
    /// Blocks the track has played since the hands' engine was last run.
    alone: u32,
}

/// Shown values, worded as in the VST3 version. None leaves it to AudiForm 2.
pub fn text_of(s: &Spec, v: f32) -> Option<String> {
    let Kind::Knob { min, max, unit, .. } = s.kind else { return None };
    let places = if max - min > 500.0 { 0 } else if max - min > 12.0 { 1 } else { 2 };
    Some(format!("{v:.places$}{unit}"))
}

impl<I: Instrument> Plugin for Native<I> {
    const INFO: Info = Info::new(I::ID, I::NAME)
        .vendor("b1g-b8lls")
        .version(env!("CARGO_PKG_VERSION"))
        .category("Keyboards")
        .instrument()
        .layout(Layout::Stereo)
        .takes_pedal()
        .editor();

    /// Numbered by their place in the engine's table: new ones may only go at its end.
    fn params() -> Vec<Param> {
        let one = |(i, s): (usize, &Spec)| {
            let id = i as u32;
            let p = match s.kind {
                Kind::Knob { min, max, skew, unit } => {
                    let p = Param::new(id, s.name, min, max, s.default).unit(unit.trim());
                    if skew != 1.0 { p.log() } else { p }
                }
                Kind::Switch => Param::toggle(id, s.name, s.default > 0.5),
                Kind::Choice(names) => Param::choice(id, s.name, names, s.default as usize),
                Kind::Drawbar => Param::int(id, s.name, 0, 8, s.default as i32),
            };
            p.group(I::PANEL.group_of(s.id))
        };
        I::Engine::INFO.params.iter().enumerate().map(one).collect()
    }

    fn param_text(id: u32, value: f32) -> Option<String> {
        I::Engine::INFO.params.get(id as usize).and_then(|s| text_of(s, value))
    }

    fn new() -> Self {
        Native { shared: Arc::default(), values: I::Engine::INFO.defaults(), rate: 0.0, two: None, alone: 0 }
    }

    fn prepare(&mut self, rate: f32, _: usize) {
        if self.two.is_none() || self.rate != rate {
            self.rate = rate;
            self.two = Some(Box::new(Two { hands: Hands::new(rate), track: Hands::new(rate) }));
        }
    }

    fn process(&mut self, ctx: &mut Context<'_>) {
        let Some(two) = self.two.as_deref_mut() else { return };
        let playing = ctx.transport().playing;
        let clicked = self.shared.clicked.get();
        let hands = if playing {
            // With nothing played live, the track's engine answers the mouse.
            self.alone = self.alone.saturating_add(1);
            two.track.click(if self.alone > 8 { clicked } else { 0 });
            &mut two.track
        } else {
            self.alone = 0;
            two.hands.click(clicked);
            &mut two.hands
        };
        let values = &mut self.values;
        ctx.for_each_segment(|seg| {
            for e in seg.events() {
                match e.kind {
                    EventKind::Param { id, value } => {
                        if let Some(v) = values.get_mut(id as usize) {
                            *v = value;
                        }
                    }
                    EventKind::Note(n) => hands.note(n),
                }
            }
            let Some((left, right)) = seg.stereo() else { return };
            for (l, r) in left.chunks_mut(BLOCK).zip(right.chunks_mut(BLOCK)) {
                let (mut a, mut b) = ([0.0; BLOCK], [0.0; BLOCK]);
                let n = l.len().min(r.len());
                hands.engine.set_params(values);
                hands.engine.render(&mut a[..n], &mut b[..n]);
                for i in 0..n {
                    l[i] += keys_dsp::common::safety(a[i]);
                    r[i] += keys_dsp::common::safety(b[i]);
                }
            }
        });
        let who = playing as usize;
        self.shared.lit[who].put(hands.midi | hands.mouse);
        self.shared.beat[who].fetch_add(1, Ordering::Relaxed);
    }

    /// A start, a stop or a jump in the song. Keys held by hand play on: AudiForm 2
    /// lets go of those one by one when it means to.
    fn reset(&mut self) {
        if let Some(two) = self.two.as_deref_mut() {
            two.track.engine.cut();
            two.track.midi = 0;
            two.track.mouse = 0;
        }
    }

    fn tail(&self) -> Tail {
        Tail::Samples((self.rate * 8.0) as u32)
    }

    fn editor(&mut self) -> Option<Box<dyn af2_plugin::editor::Editor>> {
        Some(Box::new(face::Face::new(I::PANEL, I::Engine::INFO, self.shared.clone())))
    }
}
