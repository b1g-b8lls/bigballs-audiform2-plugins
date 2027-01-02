//! Descant: up to four harmony voices, in key, as a native AudiForm 2
//! plug-in. It works on chords as well as single lines: every note of a
//! chord moves by its own interval (see `descant_dsp`).
//!
//! Parameter ids are forever: add new ones at the end, never reuse one.

pub mod face;

use std::sync::Arc;

use af2_plugin::editor::Editor;
use af2_plugin::{Context, EventKind, Info, Layout, Param, Plugin, Tail};
use descant_dsp::engine::DELAY_MAX_MS;
use descant_dsp::{Engine, Scale, Settings, Speed, Voice, VOICES};

pub mod id {
    pub const KEY: u32 = 0;
    pub const SCALE: u32 = 1;
    pub const FOLLOW: u32 = 2;
    pub const LOWEST: u32 = 3;
    pub const BODY: u32 = 4;
    pub const TONE: u32 = 5;
    pub const DRIFT: u32 = 6;
    pub const DRY: u32 = 7;
    pub const HARMONY: u32 = 8;
    pub const OUTPUT: u32 = 9;
    pub const SPEED: u32 = 10;
    pub const BYPASS: u32 = 11;
    /// Voice v's parameters start at `VOICE + v * PER_VOICE`.
    pub const VOICE: u32 = 12;
    pub const PER_VOICE: u32 = 6;
    pub const ON: u32 = 0;
    pub const STEPS: u32 = 1;
    pub const LEVEL: u32 = 2;
    pub const PAN: u32 = 3;
    pub const DETUNE: u32 = 4;
    pub const DELAY: u32 = 5;

    pub const fn voice(v: usize, which: u32) -> u32 {
        VOICE + v as u32 * PER_VOICE + which
    }
}

pub const KEYS: [&str; 12] = ["C", "C♯", "D", "E♭", "E", "F", "F♯", "G", "A♭", "A", "B♭", "B"];
pub const SCALES: [&str; 7] = ["Major", "Minor", "Harmonic minor", "Dorian", "Mixolydian", "Fixed major", "Fixed minor"];
/// The dry fader's lowest position is off.
pub const DRY_OFF: f32 = -48.0;
pub const STEPS_MAX: i32 = 9;

pub fn interval(steps: i32) -> String {
    let name = match steps.abs() {
        0 => return "Unison".into(),
        1 => "2nd",
        2 => "3rd",
        3 => "4th",
        4 => "5th",
        5 => "6th",
        6 => "7th",
        7 => "Octave",
        8 => "9th",
        _ => "10th",
    };
    format!("{name} {}", if steps > 0 { "up" } else { "down" })
}

pub fn note_name(n: i32) -> String {
    format!("{}{}", KEYS[n.rem_euclid(12) as usize], n / 12 - 1)
}

const OFF: Voice = voice(false, 2, -6.0, 0.0, 0.0, 0.0);

const fn voice(on: bool, steps: i32, level_db: f32, pan: f32, cents: f32, delay_ms: f32) -> Voice {
    Voice { on, steps, level_db, pan, cents, delay_ms }
}

const fn v(steps: i32, level_db: f32, pan: f32, cents: f32, delay_ms: f32) -> Voice {
    voice(true, steps, level_db, pan, cents, delay_ms)
}

const fn preset(melody: bool, lowest: f32, tone: f32, drift: f32, voices: [Voice; VOICES]) -> Settings {
    Settings {
        key: 0,
        scale: Scale::Major,
        melody,
        lowest,
        voices,
        body: 0.5,
        tone,
        drift,
        dry_db: 0.0,
        harmony_db: 0.0,
        output_db: -2.0,
        speed: Speed::Studio,
        bypass: false,
    }
}

/// Starting points. They leave the key and the speed as they are, and the
/// scale too unless they need a fixed one.
pub const PRESETS: [(&str, Settings); 10] = [
    ("Third above", preset(false, 48.0, 0.0, 0.15, [v(2, -5.0, -0.35, 0.0, 0.0), OFF, OFF, OFF])),
    ("Sixth below", preset(false, 55.0, 0.0, 0.15, [v(-5, -5.0, 0.3, 0.0, 0.0), OFF, OFF, OFF])),
    ("Third and fifth", preset(false, 52.0, -0.1, 0.2, [v(2, -6.0, -0.5, 0.0, 0.0), v(4, -8.0, 0.5, 0.0, 6.0), OFF, OFF])),
    // The lead on top and three voices packed under it, as vocal groups sang.
    (
        "Close harmony quartet",
        preset(true, 52.0, -0.1, 0.35, [v(-2, -3.0, -0.4, 0.0, 4.0), v(-4, -4.0, 0.4, 0.0, 7.0), v(-5, -5.0, -0.7, 0.0, 10.0), OFF]),
    ),
    // The melody doubled an octave down with the chord between.
    ("Locked hands", preset(true, 55.0, 0.0, 0.0, [v(-2, -5.0, -0.2, 0.0, 0.0), v(-4, -5.0, 0.2, 0.0, 0.0), v(-7, -3.0, 0.0, 0.0, 0.0), OFF])),
    (
        "Glee club",
        preset(false, 48.0, -0.35, 0.6, [v(2, -7.0, -0.6, 4.0, 12.0), v(4, -9.0, 0.6, -4.0, 18.0), v(-3, -8.0, 0.25, 3.0, 9.0), v(-7, -8.0, -0.2, -3.0, 15.0)]),
    ),
    ("Octave sparkle", preset(false, 55.0, 0.15, 0.1, [v(7, -10.0, -0.5, 3.0, 0.0), v(7, -12.0, 0.5, -4.0, 14.0), OFF, OFF])),
    ("Deep octave", preset(false, 48.0, -0.2, 0.0, [v(-7, -4.0, 0.0, 0.0, 0.0), OFF, OFF, OFF])),
    // No new notes: two detuned copies, like the strings of a tired upright.
    ("Barroom double", preset(false, 36.0, 0.1, 0.3, [v(0, -4.0, -0.6, 11.0, 5.0), v(0, -4.0, 0.6, -9.0, 11.0), OFF, OFF])),
    (
        "Parallel fifths",
        Settings { scale: Scale::FixedMajor, ..preset(false, 48.0, 0.0, 0.1, [v(4, -5.0, 0.3, 0.0, 0.0), v(-3, -7.0, -0.3, 0.0, 0.0), OFF, OFF]) },
    ),
];

pub fn values_for(s: &Settings) -> Vec<(u32, f32)> {
    use id::*;
    let b = |v: bool| if v { 1.0 } else { 0.0 };
    let scale = descant_dsp::scale::SCALES.iter().position(|x| *x == s.scale).unwrap_or(0);
    let mut out = vec![
        (KEY, s.key as f32),
        (SCALE, scale as f32),
        (FOLLOW, b(s.melody)),
        (LOWEST, s.lowest),
        (BODY, s.body * 100.0),
        (TONE, s.tone * 100.0),
        (DRIFT, s.drift * 100.0),
        (DRY, s.dry_db.max(DRY_OFF)),
        (HARMONY, s.harmony_db),
        (OUTPUT, s.output_db),
        (SPEED, b(s.speed == Speed::Live)),
        (BYPASS, b(s.bypass)),
    ];
    for (i, x) in s.voices.iter().enumerate() {
        out.extend([
            (voice(i, ON), b(x.on)),
            (voice(i, STEPS), x.steps as f32),
            (voice(i, LEVEL), x.level_db),
            (voice(i, PAN), x.pan * 100.0),
            (voice(i, DETUNE), x.cents),
            (voice(i, DELAY), x.delay_ms),
        ]);
    }
    out
}

/// What a preset file holds: everything but the key, the speed and, mostly,
/// the scale, which belong to the song. AudiForm 2 keeps what a preset
/// leaves out.
pub fn preset_values(s: &Settings) -> Vec<(u32, f32)> {
    use id::*;
    values_for(s).into_iter().filter(|(i, _)| !matches!(*i, KEY | SPEED | BYPASS) && (*i != SCALE || s.scale.is_fixed())).collect()
}

fn apply(s: &mut Settings, id: u32, v: f32) {
    use id::*;
    let on = v >= 0.5;
    match id {
        KEY => s.key = v.round() as i32,
        SCALE => s.scale = Scale::from_index(v.round().max(0.0) as usize),
        FOLLOW => s.melody = on,
        LOWEST => s.lowest = v,
        BODY => s.body = v / 100.0,
        TONE => s.tone = v / 100.0,
        DRIFT => s.drift = v / 100.0,
        DRY => s.dry_db = if v <= DRY_OFF { -200.0 } else { v },
        HARMONY => s.harmony_db = v,
        OUTPUT => s.output_db = v,
        SPEED => s.speed = if on { Speed::Live } else { Speed::Studio },
        BYPASS => s.bypass = on,
        _ => {
            let Some(k) = id.checked_sub(VOICE) else { return };
            let Some(x) = s.voices.get_mut((k / PER_VOICE) as usize) else { return };
            match k % PER_VOICE {
                ON => x.on = on,
                STEPS => x.steps = v.round() as i32,
                LEVEL => x.level_db = v,
                PAN => x.pan = v / 100.0,
                DETUNE => x.cents = v,
                _ => x.delay_ms = v,
            }
        }
    }
}

pub struct Descant {
    engine: Engine,
    set: Settings,
    dirty: bool,
    shown: Arc<face::Shown>,
}

impl Plugin for Descant {
    const INFO: Info = Info::new("com.b1g-b8lls.descant", "Descant")
        .vendor("b1g-b8lls")
        .version("0.2.0")
        .category("Pitch")
        .layout(Layout::Stereo)
        .editor();

    fn params() -> Vec<Param> {
        use id::*;
        let d = Settings::default();
        let mut list = vec![
            Param::choice(KEY, "Key", &KEYS, 0).group("Key"),
            Param::choice(SCALE, "Scale", &SCALES, 0).group("Key"),
            Param::choice(FOLLOW, "Harmonise", &["All notes", "Melody"], 0).group("Key"),
            Param::int(LOWEST, "Lowest note", 21, 84, 48).group("Key"),
            Param::new(BODY, "Body", 0.0, 100.0, 50.0).unit("%").group("Sound"),
            Param::new(TONE, "Tone", -100.0, 100.0, 0.0).unit("%").group("Sound"),
            Param::new(DRIFT, "Drift", 0.0, 100.0, 15.0).unit("%").group("Sound"),
            Param::new(DRY, "Original", DRY_OFF, 6.0, 0.0).unit("dB").group("Mix"),
            Param::new(HARMONY, "Harmony", -24.0, 12.0, 0.0).unit("dB").group("Mix"),
            Param::new(OUTPUT, "Output", -12.0, 6.0, 0.0).unit("dB").group("Mix"),
            Param::choice(SPEED, "Speed", &["Studio", "Live"], 0).group("Mix"),
            Param::toggle(BYPASS, "Bypass", false).group("Mix"),
        ];
        for (i, x) in d.voices.iter().enumerate() {
            let name = |what: &str| format!("Voice {} {what}", i + 1);
            let group = format!("Voice {}", i + 1);
            list.extend([
                Param::toggle(voice(i, ON), &name("on"), x.on).group(&group),
                Param::int(voice(i, STEPS), &name("interval"), -STEPS_MAX, STEPS_MAX, x.steps).group(&group),
                Param::new(voice(i, LEVEL), &name("level"), -30.0, 6.0, x.level_db).unit("dB").group(&group),
                Param::new(voice(i, PAN), &name("pan"), -100.0, 100.0, x.pan * 100.0).group(&group),
                Param::new(voice(i, DETUNE), &name("detune"), -50.0, 50.0, x.cents).unit("ct").group(&group),
                Param::new(voice(i, DELAY), &name("delay"), 0.0, DELAY_MAX_MS, x.delay_ms).unit("ms").group(&group),
            ]);
        }
        list
    }

    fn param_text(id: u32, value: f32) -> Option<String> {
        use id::*;
        let db = |v: f32| Some(format!("{v:+.1} dB"));
        match id {
            LOWEST => Some(note_name(value.round() as i32)),
            BODY | DRIFT => Some(format!("{value:.0}%")),
            TONE => Some(match value.round() as i32 {
                0 => "Even".into(),
                n if n < 0 => format!("Dark {}", -n),
                n => format!("Bright {n}"),
            }),
            DRY if value <= DRY_OFF => Some("Off".into()),
            DRY | HARMONY | OUTPUT => db(value),
            _ if id >= VOICE => match (id - VOICE) % PER_VOICE {
                STEPS => Some(interval(value.round() as i32)),
                LEVEL => db(value),
                PAN => Some(match value.round() as i32 {
                    0 => "Centre".into(),
                    n if n < 0 => format!("Left {}", -n),
                    n => format!("Right {n}"),
                }),
                DETUNE => Some(format!("{value:+.0} ct")),
                DELAY => Some(format!("{value:.0} ms")),
                _ => None,
            },
            _ => None,
        }
    }

    fn new() -> Self {
        let set = Settings::default();
        Descant { engine: Engine::new(48_000.0, set), set, dirty: false, shown: Arc::default() }
    }

    fn prepare(&mut self, sample_rate: f32, _max_block: usize) {
        self.engine = Engine::new(sample_rate, self.set);
    }

    fn reset(&mut self) {
        self.engine.reset();
    }

    fn latency(&self) -> u32 {
        self.engine.latency() as u32
    }

    fn tail(&self) -> Tail {
        // The window after the last sound, and the longest voice delay.
        Tail::Samples((self.engine.latency() * 2) as u32)
    }

    fn process(&mut self, ctx: &mut Context<'_>) {
        ctx.for_each_segment(|seg| {
            for e in seg.events() {
                if let EventKind::Param { id, value } = e.kind {
                    apply(&mut self.set, id, value);
                    self.dirty = true;
                }
            }
            if self.dirty {
                self.engine.set(self.set);
                self.dirty = false;
            }
            if let Some((l, r)) = seg.stereo() {
                self.engine.process(l, r);
            }
        });
        self.shown.store(self.engine.heard(), self.engine.likely_key());
    }

    fn editor(&mut self) -> Option<Box<dyn Editor>> {
        Some(Box::new(face::Face::new(self.shown.clone())))
    }
}

af2_plugin::export!(Descant);

#[cfg(test)]
mod tests {
    use super::*;
    use af2_plugin::host::Loaded;
    use af2_plugin::Event;

    #[test]
    fn ids_in_order_and_defaults_match_the_dsp() {
        let p = Descant::params();
        for (i, q) in p.iter().enumerate() {
            assert_eq!(q.id as usize, i, "{}", q.name);
        }
        let mut s = PRESETS[5].1;
        for q in &p {
            apply(&mut s, q.id, q.default);
        }
        assert_eq!(values_for(&s), values_for(&Settings::default()));
    }

    #[test]
    fn presets_fit_their_parameters_and_keep_the_key() {
        let p = Descant::params();
        for (name, s) in PRESETS {
            for (id, v) in preset_values(&s) {
                let q = &p[id as usize];
                assert!(v >= q.min && v <= q.max, "{name}: {} = {v}", q.name);
                assert!(id != id::KEY && id != id::SPEED);
            }
        }
    }

    #[test]
    fn it_loads_runs_and_draws() {
        assert_eq!(Descant::param_text(id::voice(1, id::STEPS), -2.0).as_deref(), Some("3rd down"));
        assert_eq!(Descant::param_text(id::LOWEST, 48.0).as_deref(), Some("C3"));
        let p = unsafe { Loaded::from_entry(af2_plugin_entry) }.unwrap();
        assert!(p.info().has_editor);
        let mut i = p.create().unwrap();
        assert!(i.prepare(48_000.0, 512));
        let ev: Vec<_> = Descant::params().iter().map(|q| Event { offset: 0, kind: EventKind::Param { id: q.id, value: q.default } }.to_raw()).collect();
        let mut wet = 0.0f32;
        for b in 0..40 {
            let x: Vec<f32> = (0..512).map(|n| ((b * 512 + n) as f32 * 0.0343).sin() * 0.3).collect();
            let (mut l, mut r) = (x.clone(), x);
            assert!(i.process(&mut [&mut l, &mut r], if b == 0 { &ev } else { &[] }, &Default::default()));
            assert!(l.iter().chain(&r).all(|v| v.is_finite()));
            // The voice sits to the left.
            wet = wet.max(l.iter().zip(&r).map(|(a, b)| (a - b).abs()).fold(0.0, f32::max));
        }
        assert!(wet > 0.01);
        let mut ed = i.create_editor().expect("a panel");
        let size = ed.size().unwrap();
        assert_eq!((size.width, size.height), (face::W, face::H));
    }
}
