//! Plain descriptions of an instrument's controls and presets.

#[derive(Clone, Copy, Debug)]
pub enum Kind {
    /// `skew` below 1 gives the low end of the range more travel.
    Knob { min: f32, max: f32, skew: f32, unit: &'static str },
    Switch,
    Choice(&'static [&'static str]),
    /// An organ drawbar, 0 to 8.
    Drawbar,
}

#[derive(Clone, Copy, Debug)]
pub struct Spec {
    /// Saved in projects, so it must never change.
    pub id: &'static str,
    pub name: &'static str,
    pub kind: Kind,
    pub default: f32,
}

pub struct Preset {
    pub name: &'static str,
    /// Whatever a preset leaves out goes to its default.
    pub values: &'static [(&'static str, f32)],
}

pub struct Info {
    pub name: &'static str,
    /// The keys the original had, as MIDI notes.
    pub low: u8,
    pub high: u8,
    pub params: &'static [Spec],
    pub presets: &'static [Preset],
}

impl Info {
    pub fn defaults(&self) -> Vec<f32> {
        self.params.iter().map(|p| p.default).collect()
    }

    pub fn index(&self, id: &str) -> Option<usize> {
        self.params.iter().position(|p| p.id == id)
    }

    pub fn preset_values(&self, preset: &Preset) -> Vec<f32> {
        let mut v = self.defaults();
        for (id, value) in preset.values {
            if let Some(i) = self.index(id) {
                v[i] = *value;
            }
        }
        v
    }
}

/// A 0 to 10 knob.
pub const fn dial(id: &'static str, name: &'static str, default: f32) -> Spec {
    knob(id, name, 0.0, 10.0, 1.0, "", default)
}

/// A -10 to 10 knob that rests in the middle.
pub const fn dial_around(id: &'static str, name: &'static str) -> Spec {
    knob(id, name, -10.0, 10.0, 1.0, "", 0.0)
}

pub const fn knob(id: &'static str, name: &'static str, min: f32, max: f32, skew: f32, unit: &'static str, default: f32) -> Spec {
    Spec { id, name, kind: Kind::Knob { min, max, skew, unit }, default }
}

pub const fn switch(id: &'static str, name: &'static str, on: bool) -> Spec {
    Spec { id, name, kind: Kind::Switch, default: if on { 1.0 } else { 0.0 } }
}

pub const fn choice(id: &'static str, name: &'static str, options: &'static [&'static str], default: usize) -> Spec {
    Spec { id, name, kind: Kind::Choice(options), default: default as f32 }
}

pub const fn drawbar(id: &'static str, name: &'static str, default: f32) -> Spec {
    Spec { id, name, kind: Kind::Drawbar, default }
}

/// Declares the `SPECS` table together with an index constant for each entry.
macro_rules! specs {
    ($($ix:ident = $spec:expr;)*) => {
        #[allow(non_camel_case_types, clippy::upper_case_acronyms, dead_code)]
        enum Ix { $($ix),* }
        $(#[allow(dead_code)] const $ix: usize = Ix::$ix as usize;)*
        static SPECS: &[$crate::spec::Spec] = &[$($spec),*];
    };
}
pub(crate) use specs;
