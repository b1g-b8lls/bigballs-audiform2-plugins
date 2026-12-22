//! Ambit: a stereo field conditioner, as a native AudiForm 2 plug-in.
//!
//! The processing follows the method in a lapsed 1980s width patent (see
//! `cutroom_dsp::ambit`): a high-passed, delayed copy of the difference
//! signal, shaped by two different mid-band lifts, added to the left and
//! taken from the right. Manual or automatic level, a mono gate and a
//! phase warning, as the patent describes; Mono Guard is our own addition.
//!
//! Parameter ids are forever: add new ones at the end, never reuse one.

pub mod face;

use std::sync::Arc;

use af2_plugin::editor::Editor;
use af2_plugin::{Context, EventKind, Info, Layout, Param, Plugin, Tail};
use cutroom_dsp::ambit::{Ambit as Proc, AmbitSettings};

pub mod id {
    pub const SPACE: u32 = 0;
    /// Shown as Distance (feet) since 0.2; the id stays.
    pub const DIMENSION: u32 = 1;
    pub const AUTO: u32 = 2;
    pub const TARGET: u32 = 3;
    pub const MONO_GUARD: u32 = 4;
    pub const OUTPUT: u32 = 5;
    pub const BYPASS: u32 = 6;
    pub const RISE: u32 = 7;
    pub const FALL: u32 = 8;
    pub const GATE: u32 = 9;
    pub const PROTECT: u32 = 10;
}

/// Starting points. Original names only. Distances sit in the patent's
/// "2 to 30 feet".
pub const PRESETS: [(&str, AmbitSettings, bool); 5] = [
    ("Gentle spread", preset(0.25, 2.0, false, -8.0, true, 0.0), false),
    ("Hollywood matrix", preset(0.5, 4.0, false, -6.0, false, -0.5), false),
    ("Auto balance", preset(1.0, 4.0, true, -6.0, false, -0.5), false),
    ("Wide room", preset(0.8, 12.0, false, -6.0, false, -1.0), false),
    ("Broadcast safe", AmbitSettings { protect: true, ..preset(0.8, 3.0, true, -10.0, true, 0.0) }, false),
];

const fn preset(space: f64, distance_ft: f64, auto: bool, target_db: f64, mono_guard: bool, output_db: f64) -> AmbitSettings {
    // Protect latches the effect off until reset, as for broadcast: only
    // the broadcast preset arms it.
    AmbitSettings { space, distance_ft, auto, target_db, rise_s: 0.4, fall_s: 0.08, gate_db: -40.0, protect: false, mono_guard, output_db }
}

pub fn values_for(s: &AmbitSettings, bypass: bool) -> Vec<(u32, f32)> {
    use id::*;
    let b = |v: bool| if v { 1.0 } else { 0.0 };
    vec![
        (SPACE, (s.space * 100.0) as f32),
        (DIMENSION, s.distance_ft as f32),
        (AUTO, b(s.auto)),
        (TARGET, s.target_db as f32),
        (MONO_GUARD, b(s.mono_guard)),
        (OUTPUT, s.output_db as f32),
        (BYPASS, b(bypass)),
        (RISE, s.rise_s as f32),
        (FALL, s.fall_s as f32),
        (GATE, s.gate_db as f32),
        (PROTECT, b(s.protect)),
    ]
}

fn apply(s: &mut AmbitSettings, bypass: &mut bool, id: u32, v: f32) {
    use id::*;
    let d = v as f64;
    let on = v >= 0.5;
    match id {
        SPACE => s.space = d / 100.0,
        DIMENSION => s.distance_ft = d,
        AUTO => s.auto = on,
        TARGET => s.target_db = d,
        MONO_GUARD => s.mono_guard = on,
        OUTPUT => s.output_db = d,
        BYPASS => *bypass = on,
        RISE => s.rise_s = d,
        FALL => s.fall_s = d,
        GATE => s.gate_db = d,
        PROTECT => s.protect = on,
        _ => {}
    }
}

pub struct Ambit {
    rate: f64,
    set: AmbitSettings,
    bypass: bool,
    proc: Proc,
    dirty: bool,
    meters: Arc<face::Meters>,
}

impl Plugin for Ambit {
    const INFO: Info = Info::new("com.b1g-b8lls.ambit", "Ambit")
        .vendor("b1g-b8lls")
        .version("0.1.0")
        .category("Stereo")
        .layout(Layout::Stereo)
        .editor();

    fn params() -> Vec<Param> {
        use id::*;
        vec![
            Param::new(SPACE, "Space", 0.0, 150.0, 40.0).unit("%"),
            Param::new(DIMENSION, "Distance", 0.0, 30.0, 4.0).unit("ft"),
            Param::toggle(AUTO, "Auto", false),
            Param::new(TARGET, "Target", -20.0, 0.0, -6.0).unit("dB"),
            Param::toggle(MONO_GUARD, "Mono Guard", false),
            Param::new(OUTPUT, "Output", -12.0, 6.0, 0.0).unit("dB"),
            Param::toggle(BYPASS, "Bypass", false),
            Param::new(RISE, "Rise", 0.05, 3.0, 0.4).unit("s").log(),
            Param::new(FALL, "Fall", 0.01, 1.0, 0.08).unit("s").log(),
            Param::new(GATE, "Mono Gate", -60.0, -20.0, -40.0).unit("dB"),
            Param::toggle(PROTECT, "Protect", false),
        ]
    }

    fn param_text(id: u32, value: f32) -> Option<String> {
        use id::*;
        match id {
            SPACE => Some(format!("{value:.0}%")),
            DIMENSION => Some(format!("{value:.1} ft ({:.1} ms)", value as f64 / cutroom_dsp::ambit::FEET_PER_SECOND * 1000.0)),
            RISE | FALL if value < 1.0 => Some(format!("{:.0} ms", value * 1000.0)),
            RISE | FALL => Some(format!("{value:.1} s")),
            GATE => Some(format!("{value:.0} dB")),
            TARGET => Some(format!("{value:.0} dB")),
            OUTPUT => Some(format!("{value:+.1} dB")),
            _ => None,
        }
    }

    fn new() -> Self {
        let set = AmbitSettings::default();
        Ambit { rate: 48_000.0, set, bypass: false, proc: Proc::new(48_000.0, set), dirty: false, meters: Arc::new(face::Meters::default()) }
    }

    fn prepare(&mut self, sample_rate: f32, _max_block: usize) {
        self.rate = sample_rate as f64;
        self.proc = Proc::new(self.rate, self.set);
    }

    fn reset(&mut self) {
        self.proc.reset();
    }

    fn latency(&self) -> u32 {
        0
    }

    fn tail(&self) -> Tail {
        Tail::Samples((self.rate * cutroom_dsp::ambit::DISTANCE_MAX_FT / cutroom_dsp::ambit::FEET_PER_SECOND) as u32 + 1)
    }

    fn process(&mut self, ctx: &mut Context<'_>) {
        ctx.for_each_segment(|seg| {
            for e in seg.events() {
                if let EventKind::Param { id, value } = e.kind {
                    apply(&mut self.set, &mut self.bypass, id, value);
                    self.dirty = true;
                }
            }
            if self.dirty {
                self.proc.set(self.set);
                self.dirty = false;
            }
            if self.meters.take_reset() {
                self.proc.reset_alarms();
            }
            if let Some((l, r)) = seg.stereo() {
                if !self.bypass {
                    self.proc.process(l, r);
                }
                self.meters.store(self.proc.ratio_db() as f32, self.proc.gain() as f32, self.proc.phase_warning() as f32);
                self.meters.store_latches(self.proc.alarm(), self.proc.clip());
            }
        });
    }

    fn editor(&mut self) -> Option<Box<dyn Editor>> {
        Some(Box::new(face::Face::new(self.meters.clone())))
    }
}

af2_plugin::export!(Ambit);

#[cfg(test)]
mod tests {
    use super::*;
    use af2_plugin::host::Loaded;
    use af2_plugin::Event;

    #[test]
    fn ids_in_order_and_defaults_match_the_dsp() {
        let p = Ambit::params();
        for (i, q) in p.iter().enumerate() {
            assert_eq!(q.id as usize, i, "{}", q.name);
        }
        let mut s = PRESETS[3].1;
        let mut b = true;
        for q in &p {
            apply(&mut s, &mut b, q.id, q.default);
        }
        assert_eq!(values_for(&s, b), values_for(&AmbitSettings::default(), false));
    }

    #[test]
    fn presets_fit_their_parameters() {
        let p = Ambit::params();
        for (name, s, b) in PRESETS {
            for (id, v) in values_for(&s, b) {
                let q = &p[id as usize];
                assert!(v >= q.min && v <= q.max, "{name}: {} = {v}", q.name);
            }
        }
    }

    #[test]
    fn it_loads_runs_and_draws() {
        assert_eq!(Ambit::param_text(id::DIMENSION, 4.0).as_deref(), Some("4.0 ft (3.6 ms)"));
        let p = unsafe { Loaded::from_entry(af2_plugin_entry) }.unwrap();
        assert!(p.info().has_editor);
        let mut i = p.create().unwrap();
        assert!(i.prepare(48_000.0, 512));
        let ev: Vec<_> = Ambit::params().iter().map(|q| Event { offset: 0, kind: EventKind::Param { id: q.id, value: q.default } }.to_raw()).collect();
        let mut l: Vec<f32> = (0..512).map(|n| (n as f32 * 0.05).sin() * 0.3).collect();
        let mut r: Vec<f32> = (0..512).map(|n| (n as f32 * 0.07).sin() * 0.3).collect();
        assert!(i.process(&mut [&mut l, &mut r], &ev, &Default::default()));
        assert!(l.iter().chain(&r).all(|v| v.is_finite()));
        let mut ed = i.create_editor().expect("a panel");
        let size = ed.size().unwrap();
        assert_eq!((size.width, size.height), (face::W, face::H));
    }
}
