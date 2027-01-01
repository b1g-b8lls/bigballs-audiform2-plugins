//! Wraps any [`Engine`] as a VST3 and CLAP instrument. Each plugin crate only
//! supplies an [`Instrument`]: which engine, its identifiers, and its panel.

mod gfx;
#[path = "../../face/layout.rs"]
pub mod layout;
#[path = "../../face/paint.rs"]
mod paint;
mod panel;
mod widgets;

pub use keys_dsp;
pub use nice_plug;
pub use egui::Color32 as Color;
pub use layout::{rgb, Group, Item, Look, Panel, Theme};
pub use panel::PanelApp;

/// What a file that describes a panel needs.
pub mod panel_kit {
    pub use crate::layout::{rgb, Group, Item, Look::*, Panel, Theme};
    pub use crate::Color;
}

use keys_dsp::{Control, Engine, Kind, Spec, BLOCK};
use nice_plug::midi::Key;
use nice_plug::prelude::*;
use nice_plug_egui::{EguiEditor, EguiEditorState, EguiNiceSettings, RepaintNotifier};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

pub trait Instrument: Send + Sync + 'static {
    type Engine: Engine;
    const NAME: &'static str;
    const DESCRIPTION: &'static str;
    /// Hosts find a saved plugin by these, so they can never change.
    const VST3_ID: [u8; 16];
    const CLAP_ID: &'static str;
    const PANEL: &'static Panel;
}

pub enum Knob {
    Float(FloatParam),
    Int(IntParam),
    Bool(BoolParam),
}

impl Knob {
    fn new(s: &Spec) -> Self {
        match s.kind {
            Kind::Knob { min, max, skew, unit } => {
                let range = if skew == 1.0 { FloatRange::Linear { min, max } } else { FloatRange::Skewed { min, max, factor: skew } };
                let places = if max - min > 500.0 { 0 } else if max - min > 12.0 { 1 } else { 2 };
                Knob::Float(FloatParam::new(s.name, s.default, range).with_unit(unit).with_value_to_string(Arc::new(move |v| format!("{v:.places$}"))))
            }
            Kind::Drawbar => Knob::Int(IntParam::new(s.name, s.default as i32, IntRange::Linear { min: 0, max: 8 })),
            Kind::Choice(names) => Knob::Int(
                IntParam::new(s.name, s.default as i32, IntRange::Linear { min: 0, max: names.len() as i32 - 1 })
                    .with_value_to_string(Arc::new(move |v| names[(v.max(0) as usize).min(names.len() - 1)].to_string()))
                    .with_string_to_value(Arc::new(move |t| {
                        let t = t.trim();
                        names.iter().position(|n| n.eq_ignore_ascii_case(t)).map(|i| i as i32).or_else(|| t.parse().ok())
                    })),
            ),
            Kind::Switch => Knob::Bool(BoolParam::new(s.name, s.default > 0.5)),
        }
    }
    pub fn ptr(&self) -> ParamPtr {
        match self {
            Knob::Float(p) => p.as_ptr(),
            Knob::Int(p) => p.as_ptr(),
            Knob::Bool(p) => p.as_ptr(),
        }
    }
    pub fn plain(&self) -> f32 {
        match self {
            Knob::Float(p) => p.value(),
            Knob::Int(p) => p.value() as f32,
            Knob::Bool(p) => p.value() as u8 as f32,
        }
    }
    pub fn normalized(&self) -> f32 {
        match self {
            Knob::Float(p) => p.unmodulated_normalized_value(),
            Knob::Int(p) => p.unmodulated_normalized_value(),
            Knob::Bool(p) => p.unmodulated_normalized_value(),
        }
    }
    pub fn normalize(&self, plain: f32) -> f32 {
        match self {
            Knob::Float(p) => p.preview_normalized(plain),
            Knob::Int(p) => p.preview_normalized(plain.round() as i32),
            Knob::Bool(p) => p.preview_normalized(plain > 0.5),
        }
    }
    pub fn text(&self) -> String {
        match self {
            Knob::Float(p) => p.to_string(),
            Knob::Int(p) => p.to_string(),
            Knob::Bool(p) => p.to_string(),
        }
    }
}

/// The parameters, built from the engine's own table.
pub struct Knobs {
    pub specs: &'static [Spec],
    pub all: Vec<Knob>,
    groups: Vec<String>,
}

// Safety: the pointers lead into `all`, which is never changed after it is made
// and lives as long as this object.
unsafe impl Params for Knobs {
    fn param_map(&self) -> Vec<(String, ParamPtr, String)> {
        self.specs.iter().zip(&self.all).zip(&self.groups).map(|((s, k), g)| (s.id.to_string(), k.ptr(), g.clone())).collect()
    }
}

/// What the panel and the audio thread tell each other.
#[derive(Default)]
pub struct Shared {
    /// Keys pressed with the mouse.
    pub clicked: [AtomicU64; 2],
    /// Keys sounding right now, to light up.
    pub lit: [AtomicU64; 2],
}

fn bits(a: &[AtomicU64; 2]) -> u128 {
    a[0].load(Ordering::Relaxed) as u128 | (a[1].load(Ordering::Relaxed) as u128) << 64
}

fn put(a: &[AtomicU64; 2], v: u128) {
    a[0].store(v as u64, Ordering::Relaxed);
    a[1].store((v >> 64) as u64, Ordering::Relaxed);
}

pub struct Keys<I: Instrument> {
    params: Arc<Knobs>,
    shared: Arc<Shared>,
    editor: Arc<EguiEditorState>,
    engine: Option<I::Engine>,
    rate: f32,
    values: Vec<f32>,
    midi: u128,
    mouse: u128,
}

impl<I: Instrument> Default for Keys<I> {
    fn default() -> Self {
        let specs = I::Engine::INFO.params;
        let (w, h) = I::PANEL.size;
        Keys {
            params: Arc::new(Knobs {
                specs,
                all: specs.iter().map(Knob::new).collect(),
                groups: specs.iter().map(|s| I::PANEL.group_of(s.id).to_string()).collect(),
            }),
            shared: Arc::default(),
            editor: EguiEditorState::from_size(nice_plug_egui::baseview::dpi::LogicalSize::new(w, h), 1.0),
            engine: None,
            rate: 0.0,
            values: vec![0.0; specs.len()],
            midi: 0,
            mouse: 0,
        }
    }
}

impl<I: Instrument> Plugin for Keys<I> {
    const NAME: &'static str = I::NAME;
    const VENDOR: &'static str = "b1g-b8lls";
    const URL: &'static str = "https://github.com/b1g-b8lls";
    const EMAIL: &'static str = "";
    const VERSION: &'static str = env!("CARGO_PKG_VERSION");
    const AUDIO_IO_LAYOUTS: &'static [AudioIOLayout] = &[AudioIOLayout {
        main_input_channels: None,
        main_output_channels: NonZeroU32::new(2),
        ..AudioIOLayout::const_default()
    }];
    const MIDI_INPUT: MidiConfig = MidiConfig::MidiCCs;
    type Editor = EguiEditor<PanelApp>;
    type SysExMessage = ();
    type BackgroundTask = ();

    fn params(&self) -> Arc<dyn Params> {
        self.params.clone()
    }

    fn editor(&mut self, _: AsyncExecutor<Self>) -> Option<Self::Editor> {
        let app = PanelApp::new(I::PANEL, I::Engine::INFO, self.params.clone(), self.shared.clone());
        let hint = ResizeHint { can_resize: true, ..Default::default() };
        let settings = EguiNiceSettings::new().with_tile(I::NAME).with_resize_hint(hint);
        nice_plug_egui::create_egui_editor(self.editor.clone(), RepaintNotifier::new(), settings, app)
    }

    fn activate(&mut self, _: &AudioIOLayout, config: &BufferConfig, _: &mut impl ActivateContext<Self>) -> bool {
        if self.engine.is_none() || self.rate != config.sample_rate {
            self.rate = config.sample_rate;
            self.engine = Some(I::Engine::new(config.sample_rate));
            self.midi = 0;
            self.mouse = 0;
        }
        true
    }

    fn reset(&mut self) {
        if let Some(e) = &mut self.engine {
            e.control(Control::AllOff);
        }
        self.midi = 0;
        self.mouse = 0;
    }

    fn process(&mut self, buffer: &mut Buffer, _: &mut AuxiliaryBuffers, context: &mut impl ProcessContext<Self>) -> ProcessStatus {
        let Some(engine) = &mut self.engine else { return ProcessStatus::Error("not activated") };
        let clicked = bits(&self.shared.clicked);
        let changed = clicked ^ self.mouse;
        for n in (0..128u8).filter(|n| changed >> n & 1 == 1) {
            if clicked >> n & 1 == 1 {
                engine.note_on(n, 0.75);
            } else {
                engine.note_off(n);
            }
        }
        self.mouse = clicked;

        let total = buffer.samples();
        let [left, right] = buffer.as_slice() else { return ProcessStatus::Error("needs a stereo output") };
        let mut event = context.next_event();
        let mut at = 0;
        while at < total {
            while let Some(e) = event {
                if e.timing() as usize > at {
                    break;
                }
                match e {
                    NoteEvent::NoteOn { key: Key::Number(note @ 0..=127), velocity, .. } => {
                        engine.note_on(note, velocity);
                        self.midi |= 1 << note;
                    }
                    NoteEvent::NoteOff { key, .. } | NoteEvent::Choke { key, .. } => match key {
                        Key::Number(note @ 0..=127) => {
                            engine.note_off(note);
                            self.midi &= !(1 << note);
                        }
                        Key::Wildcard => {
                            engine.control(Control::AllOff);
                            self.midi = 0;
                        }
                        _ => {}
                    },
                    NoteEvent::MidiPitchBend { value, .. } => engine.control(Control::Bend(value * 2.0 - 1.0)),
                    NoteEvent::MidiCC { cc, value, .. } => match cc {
                        1 => engine.control(Control::Wheel(value)),
                        11 => engine.control(Control::Expression(value)),
                        64 => engine.control(Control::Pedal(value >= 0.5)),
                        120 | 123 => {
                            engine.control(Control::AllOff);
                            self.midi = 0;
                        }
                        _ => {}
                    },
                    _ => {}
                }
                event = context.next_event();
            }
            let until = event.as_ref().map_or(total, |e| (e.timing() as usize).min(total));
            let len = (until - at).clamp(1, BLOCK);
            for (v, k) in self.values.iter_mut().zip(&self.params.all) {
                *v = k.plain();
            }
            engine.set_params(&self.values);
            let (l, r) = (&mut left[at..at + len], &mut right[at..at + len]);
            engine.render(l, r);
            for x in l.iter_mut().chain(r) {
                *x = keys_dsp::common::safety(*x);
            }
            at += len;
        }
        put(&self.shared.lit, self.midi | self.mouse);
        ProcessStatus::KeepAlive
    }
}

impl<I: Instrument> ClapPlugin for Keys<I> {
    const CLAP_ID: &'static str = I::CLAP_ID;
    const CLAP_DESCRIPTION: Option<&'static str> = Some(I::DESCRIPTION);
    const CLAP_MANUAL_URL: Option<&'static str> = None;
    const CLAP_SUPPORT_URL: Option<&'static str> = None;
    const CLAP_FEATURES: &'static [ClapFeature] = &[ClapFeature::Instrument, ClapFeature::Synthesizer, ClapFeature::Stereo];
}

impl<I: Instrument> Vst3Plugin for Keys<I> {
    const VST3_CLASS_ID: [u8; 16] = I::VST3_ID;
    const VST3_SUBCATEGORIES: &'static [Vst3SubCategory] = &[Vst3SubCategory::Instrument, Vst3SubCategory::Synth, Vst3SubCategory::Stereo];
}
