//! Cutroom: a cut-to-disc mastering chain voiced after two mid-1960s studio
//! systems, as a native AudiForm 2 plug-in.
//!
//! Tape replay, program EQ, a valve limiter and the cutting stage run in
//! that order (see `cutroom-dsp`). The Chain switch picks the voicing:
//! West Coast '65 uses the variable-mu limiter, London '65 the cutting-room
//! peak limiter. The presets in `presets/` load each chain's own settings
//! for every stage, and four styles after producers and engineers.
//!
//! Parameter ids are forever: add new ones at the end, never reuse one.

pub mod face;

use std::sync::Arc;

use af2_plugin::editor::Editor;
use af2_plugin::{Context, EventKind, Info, Layout, Param, Plugin, Tail};
use cutroom_dsp::chain::{Chain, ChainSettings, Voicing};
use cutroom_dsp::cut::{Format, Lathe};
use cutroom_dsp::limiter::{Link, OperatingTime};
use cutroom_dsp::tape::{Machine, Speed};

pub mod id {
    pub const CHAIN: u32 = 0;
    pub const TAPE_SPEED: u32 = 1;
    pub const TAPE_DRIVE: u32 = 2;
    pub const FLUTTER: u32 = 3;
    pub const HISS: u32 = 4;
    pub const HEAD_BUMP: u32 = 5;
    pub const LOW_FREQ: u32 = 6;
    pub const LOW_BOOST: u32 = 7;
    pub const LOW_CUT: u32 = 8;
    pub const HIGH_FREQ: u32 = 9;
    pub const HIGH_BOOST: u32 = 10;
    pub const BANDWIDTH: u32 = 11;
    pub const HIGH_CUT_FREQ: u32 = 12;
    pub const HIGH_CUT: u32 = 13;
    pub const VALVE: u32 = 14;
    pub const LIM_INPUT: u32 = 15;
    pub const THRESHOLD: u32 = 16;
    pub const TIME: u32 = 17;
    pub const ATTACK: u32 = 18;
    pub const RECOVERY: u32 = 19;
    pub const WEIGHTING: u32 = 20;
    pub const LINK: u32 = 21;
    pub const LIM_OUTPUT: u32 = 22;
    pub const FORMAT: u32 = 23;
    pub const MONO_BASS: u32 = 24;
    pub const HF_LIMIT: u32 = 25;
    pub const PLAYBACK: u32 = 26;
    pub const MONO_OUT: u32 = 27;
    pub const TRIM: u32 = 28;
    pub const BYPASS_TAPE: u32 = 29;
    pub const BYPASS_EQ: u32 = 30;
    pub const BYPASS_LIMITER: u32 = 31;
    pub const BYPASS_CUT: u32 = 32;
    pub const WIDTH: u32 = 33;
    pub const WIDTH_ABOVE: u32 = 34;
    pub const SIDE_AIR: u32 = 35;
    pub const CHAMBER_RETURN: u32 = 36;
    pub const DECAY: u32 = 37;
    pub const PREDELAY: u32 = 38;
    pub const TONE: u32 = 39;
    pub const BYPASS_CHAMBER: u32 = 40;
    pub const MACHINE: u32 = 41;
    pub const LATHE: u32 = 42;
}

const CHAINS: [&str; 2] = ["West Coast '65", "London '65"];
const SPEEDS: [&str; 2] = ["15 ips", "30 ips"];
const MACHINES: [&str; 3] = ["US Valve", "UK Valve", "US Solid-State"];
const LATHES: [&str; 2] = ["Commercial", "Hi-Fi"];
const LOW_FREQS: [&str; 4] = ["20 Hz", "30 Hz", "60 Hz", "100 Hz"];
const HIGH_FREQS: [&str; 7] = ["3 kHz", "4 kHz", "5 kHz", "8 kHz", "10 kHz", "12 kHz", "16 kHz"];
const CUT_FREQS: [&str; 3] = ["5 kHz", "10 kHz", "20 kHz"];
const ATTACKS: [&str; 2] = ["Slow", "Fast"];
const LINKS: [&str; 2] = ["Left-Right", "Mid-Side"];
const FORMATS: [&str; 2] = ["LP", "45"];
const MONO_BASS_FREQS: [&str; 5] = ["Off", "30 Hz", "70 Hz", "250 Hz", "700 Hz"];

/// Hiss at or below this level is off.
const HISS_OFF_DB: f32 = -90.0;
/// Oversampling for the tape and limiter stages.
const OVERSAMPLE: usize = 2;

fn idx(v: f32, n: usize) -> usize {
    (v.round().max(0.0) as usize).min(n - 1)
}

/// The parameter values (in their own units) for a chain setting: how a
/// preset or a voicing becomes what AudiForm 2 stores.
pub fn values_for(s: &ChainSettings) -> Vec<(u32, f32)> {
    use id::*;
    let b = |v: bool| if v { 1.0 } else { 0.0 };
    let (input, output) = match s.voicing {
        Voicing::WestCoast65 => (s.vari_mu.input_db, s.vari_mu.output_db),
        Voicing::London65 => (s.cutting.input_db, s.cutting.output_db),
    };
    let link = match s.voicing {
        Voicing::WestCoast65 => s.vari_mu.link,
        Voicing::London65 => s.cutting.link,
    };
    vec![
        (CHAIN, if s.voicing == Voicing::WestCoast65 { 0.0 } else { 1.0 }),
        (TAPE_SPEED, if s.tape.speed == Speed::Ips15 { 0.0 } else { 1.0 }),
        (TAPE_DRIVE, s.tape.drive_db as f32),
        (FLUTTER, (s.tape.flutter * 100.0) as f32),
        (HISS, s.tape.hiss_db.map_or(HISS_OFF_DB, |d| d as f32)),
        (HEAD_BUMP, s.tape.bump_db as f32),
        (LOW_FREQ, s.eq.low_freq as f32),
        (LOW_BOOST, s.eq.low_boost as f32),
        (LOW_CUT, s.eq.low_cut as f32),
        (HIGH_FREQ, s.eq.high_freq as f32),
        (HIGH_BOOST, s.eq.high_boost as f32),
        (BANDWIDTH, s.eq.bandwidth as f32),
        (HIGH_CUT_FREQ, s.eq.cut_freq as f32),
        (HIGH_CUT, s.eq.high_cut as f32),
        (VALVE, (s.eq.valve * 100.0) as f32),
        (LIM_INPUT, input as f32),
        (THRESHOLD, s.vari_mu.threshold_db as f32),
        (TIME, (s.vari_mu.time + 1) as f32),
        (ATTACK, if s.cutting.operating == OperatingTime::Slow { 0.0 } else { 1.0 }),
        (RECOVERY, (s.cutting.recovery + 1) as f32),
        (WEIGHTING, s.cutting.weighting as f32),
        (LINK, if link == Link::LeftRight { 0.0 } else { 1.0 }),
        (LIM_OUTPUT, output as f32),
        (FORMAT, if s.cut.format == Format::Lp { 0.0 } else { 1.0 }),
        (MONO_BASS, s.cut.mono_below.map_or(0.0, |i| (i + 1) as f32)),
        (HF_LIMIT, s.cut.hf_limit_db as f32),
        (PLAYBACK, b(s.cut.playback)),
        (MONO_OUT, b(s.mono_out)),
        (TRIM, s.trim_db as f32),
        (BYPASS_TAPE, b(s.bypass.tape)),
        (BYPASS_EQ, b(s.bypass.eq)),
        (BYPASS_LIMITER, b(s.bypass.limiter)),
        (BYPASS_CUT, b(s.bypass.cut)),
        (WIDTH, (s.space.width * 100.0) as f32),
        (WIDTH_ABOVE, s.space.width_above_hz as f32),
        (SIDE_AIR, s.space.side_air_db as f32),
        (CHAMBER_RETURN, (s.chamber.return_level * 100.0) as f32),
        (DECAY, s.chamber.decay_s as f32),
        (PREDELAY, s.chamber.predelay_ms as f32),
        (TONE, (s.chamber.tone_hz / 1000.0) as f32),
        (BYPASS_CHAMBER, b(s.bypass.chamber)),
        (MACHINE, Machine::ALL.iter().position(|m| *m == s.tape.machine).unwrap_or(0) as f32),
        (LATHE, if s.cut.lathe == Lathe::Commercial { 0.0 } else { 1.0 }),
    ]
}

/// Applies one parameter change to the settings.
pub fn apply(s: &mut ChainSettings, id: u32, v: f32) {
    use id::*;
    let d = v as f64;
    let on = v >= 0.5;
    match id {
        CHAIN => s.voicing = if idx(v, 2) == 0 { Voicing::WestCoast65 } else { Voicing::London65 },
        TAPE_SPEED => s.tape.speed = if idx(v, 2) == 0 { Speed::Ips15 } else { Speed::Ips30 },
        TAPE_DRIVE => s.tape.drive_db = d,
        FLUTTER => s.tape.flutter = d / 100.0,
        HISS => s.tape.hiss_db = if v <= HISS_OFF_DB { None } else { Some(d) },
        HEAD_BUMP => s.tape.bump_db = d,
        LOW_FREQ => s.eq.low_freq = idx(v, 4),
        LOW_BOOST => s.eq.low_boost = d,
        LOW_CUT => s.eq.low_cut = d,
        HIGH_FREQ => s.eq.high_freq = idx(v, 7),
        HIGH_BOOST => s.eq.high_boost = d,
        BANDWIDTH => s.eq.bandwidth = d,
        HIGH_CUT_FREQ => s.eq.cut_freq = idx(v, 3),
        HIGH_CUT => s.eq.high_cut = d,
        VALVE => s.eq.valve = d / 100.0,
        LIM_INPUT => {
            s.vari_mu.input_db = d;
            s.cutting.input_db = d;
        }
        THRESHOLD => s.vari_mu.threshold_db = d,
        TIME => s.vari_mu.time = idx(v - 1.0, 6),
        ATTACK => s.cutting.operating = if idx(v, 2) == 0 { OperatingTime::Slow } else { OperatingTime::Fast },
        RECOVERY => s.cutting.recovery = idx(v - 1.0, 6),
        WEIGHTING => s.cutting.weighting = idx(v, 5),
        LINK => {
            let l = if idx(v, 2) == 0 { Link::LeftRight } else { Link::MidSide };
            s.vari_mu.link = l;
            s.cutting.link = l;
        }
        LIM_OUTPUT => {
            s.vari_mu.output_db = d;
            s.cutting.output_db = d;
        }
        FORMAT => s.cut.format = if idx(v, 2) == 0 { Format::Lp } else { Format::Single },
        MONO_BASS => s.cut.mono_below = idx(v, 5).checked_sub(1),
        HF_LIMIT => s.cut.hf_limit_db = d,
        PLAYBACK => s.cut.playback = on,
        MONO_OUT => s.mono_out = on,
        TRIM => s.trim_db = d,
        BYPASS_TAPE => s.bypass.tape = on,
        BYPASS_EQ => s.bypass.eq = on,
        BYPASS_LIMITER => s.bypass.limiter = on,
        BYPASS_CUT => s.bypass.cut = on,
        WIDTH => s.space.width = d / 100.0,
        WIDTH_ABOVE => s.space.width_above_hz = d,
        SIDE_AIR => s.space.side_air_db = d,
        CHAMBER_RETURN => s.chamber.return_level = d / 100.0,
        DECAY => s.chamber.decay_s = d,
        PREDELAY => s.chamber.predelay_ms = d,
        TONE => s.chamber.tone_hz = d * 1000.0,
        BYPASS_CHAMBER => s.bypass.chamber = on,
        MACHINE => s.tape.machine = Machine::ALL[idx(v, 3)],
        LATHE => s.cut.lathe = if idx(v, 2) == 0 { Lathe::Commercial } else { Lathe::HiFi },
        _ => {}
    }
}

pub struct Cutroom {
    rate: f64,
    set: ChainSettings,
    chain: Chain,
    /// A setting changed in this segment; the chain takes it once.
    dirty: bool,
    /// What the panel's meters show.
    meters: Arc<face::Meters>,
}

impl Plugin for Cutroom {
    const INFO: Info = Info::new("com.b1g-b8lls.cutroom", "Cutroom")
        .vendor("b1g-b8lls")
        .version("0.1.0")
        .category("Mastering")
        .layout(Layout::Stereo)
        .editor();

    fn params() -> Vec<Param> {
        use id::*;
        vec![
            Param::choice(CHAIN, "Chain", &CHAINS, 1).group("Chain"),
            Param::choice(TAPE_SPEED, "Speed", &SPEEDS, 0).group("Tape"),
            Param::new(TAPE_DRIVE, "Drive", 0.0, 12.0, 2.0).unit("dB").group("Tape"),
            Param::new(FLUTTER, "Wow & Flutter", 0.0, 200.0, 80.0).unit("%").group("Tape"),
            Param::new(HISS, "Hiss", HISS_OFF_DB, -40.0, HISS_OFF_DB).unit("dB").group("Tape"),
            Param::new(HEAD_BUMP, "Head Bump", 0.0, 4.0, 1.0).unit("dB").group("Tape"),
            Param::choice(LOW_FREQ, "Low Freq", &LOW_FREQS, 3).group("Program EQ"),
            Param::new(LOW_BOOST, "Low Boost", 0.0, 10.0, 1.0).group("Program EQ"),
            Param::new(LOW_CUT, "Low Cut", 0.0, 10.0, 0.0).group("Program EQ"),
            Param::choice(HIGH_FREQ, "High Freq", &HIGH_FREQS, 4).group("Program EQ"),
            Param::new(HIGH_BOOST, "High Boost", 0.0, 10.0, 1.0).group("Program EQ"),
            Param::new(BANDWIDTH, "Bandwidth", 0.0, 10.0, 7.0).group("Program EQ"),
            Param::choice(HIGH_CUT_FREQ, "High Cut Freq", &CUT_FREQS, 1).group("Program EQ"),
            Param::new(HIGH_CUT, "High Cut", 0.0, 10.0, 2.0).group("Program EQ"),
            Param::new(VALVE, "Valve", 0.0, 100.0, 30.0).unit("%").group("Program EQ"),
            Param::new(LIM_INPUT, "Input", -12.0, 18.0, 2.0).unit("dB").group("Limiter"),
            Param::new(THRESHOLD, "Threshold", -30.0, 0.0, -14.0).unit("dB").group("Limiter"),
            Param::int(TIME, "Time Constant", 1, 6, 2).group("Limiter"),
            Param::choice(ATTACK, "Operating Time", &ATTACKS, 0).group("Limiter"),
            Param::int(RECOVERY, "Recovery", 1, 6, 3).group("Limiter"),
            Param::int(WEIGHTING, "Weighting", 0, 4, 2).group("Limiter"),
            Param::choice(LINK, "Link", &LINKS, 0).group("Limiter"),
            Param::new(LIM_OUTPUT, "Output", -12.0, 18.0, 2.0).unit("dB").group("Limiter"),
            Param::choice(FORMAT, "Format", &FORMATS, 0).group("Cut"),
            Param::choice(MONO_BASS, "Mono Bass Below", &MONO_BASS_FREQS, 3).group("Cut"),
            Param::new(HF_LIMIT, "HF Limit", -12.0, 12.0, 0.0).unit("dB").group("Cut"),
            Param::toggle(PLAYBACK, "Playback Colour", false).group("Cut"),
            Param::toggle(MONO_OUT, "Mono Out", false).group("Output"),
            Param::new(TRIM, "Trim", -12.0, 12.0, 0.0).unit("dB").group("Output"),
            Param::toggle(BYPASS_TAPE, "Bypass Tape", false).group("Bypass"),
            Param::toggle(BYPASS_EQ, "Bypass EQ", false).group("Bypass"),
            Param::toggle(BYPASS_LIMITER, "Bypass Limiter", false).group("Bypass"),
            Param::toggle(BYPASS_CUT, "Bypass Cut", false).group("Bypass"),
            Param::new(WIDTH, "Width", 0.0, 200.0, 100.0).unit("%").group("Space"),
            Param::new(WIDTH_ABOVE, "Width Above", 60.0, 1_000.0, 200.0).unit("Hz").log().group("Space"),
            Param::new(SIDE_AIR, "Side Air", 0.0, 4.0, 0.0).unit("dB").group("Space"),
            Param::new(CHAMBER_RETURN, "Chamber Return", 0.0, 100.0, 0.0).unit("%").group("Chamber"),
            Param::new(DECAY, "Decay", 0.3, 4.5, 1.6).unit("s").log().group("Chamber"),
            Param::new(PREDELAY, "Pre-delay", 0.0, 250.0, 30.0).unit("ms").group("Chamber"),
            Param::new(TONE, "Tone", 2.0, 10.0, 5.5).unit("kHz").log().group("Chamber"),
            Param::toggle(BYPASS_CHAMBER, "Bypass Chamber", false).group("Bypass"),
            Param::choice(MACHINE, "Machine", &MACHINES, 1).group("Tape"),
            Param::choice(LATHE, "Lathe", &LATHES, 1).group("Cut"),
        ]
    }

    fn param_text(id: u32, value: f32) -> Option<String> {
        use id::*;
        match id {
            HISS if value <= HISS_OFF_DB => Some("Off".into()),
            TAPE_DRIVE | HEAD_BUMP | LIM_INPUT | LIM_OUTPUT | HF_LIMIT | TRIM | SIDE_AIR => Some(format!("{value:+.1} dB")),
            THRESHOLD | HISS => Some(format!("{value:.1} dB")),
            LOW_BOOST | LOW_CUT | HIGH_BOOST | BANDWIDTH | HIGH_CUT => Some(format!("{value:.1}")),
            CHAMBER_RETURN if value <= 0.0 => Some("Off".into()),
            DECAY => Some(format!("{value:.1} s")),
            PREDELAY => Some(format!("{value:.0} ms")),
            TONE => Some(format!("{value:.1} kHz")),
            TIME | RECOVERY | WEIGHTING => Some(format!("{}", value.round() as i32)),
            _ => None,
        }
    }

    fn new() -> Self {
        let set = ChainSettings::voiced(Voicing::London65);
        Cutroom {
            rate: 48_000.0,
            set,
            chain: Chain::new(48_000.0, OVERSAMPLE, set),
            dirty: false,
            meters: Arc::new(face::Meters::default()),
        }
    }

    fn prepare(&mut self, sample_rate: f32, _max_block: usize) {
        self.rate = sample_rate as f64;
        self.chain = Chain::new(self.rate, OVERSAMPLE, self.set);
    }

    fn reset(&mut self) {
        self.chain.reset();
    }

    fn latency(&self) -> u32 {
        self.chain.latency() as u32
    }

    fn tail(&self) -> Tail {
        // The longest limiter release; the filters ring far less.
        Tail::Samples((self.rate * 0.05) as u32)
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
                self.chain.set(self.set);
                self.dirty = false;
            }
            if let Some((l, r)) = seg.stereo() {
                self.chain.process(l, r);
                let peak = l.iter().chain(r.iter()).fold(0f32, |m, v| m.max(v.abs()));
                self.meters.store(self.chain.gain_reduction_db() as f32, self.chain.hf_reduction_db() as f32, peak);
            }
        });
    }

    fn editor(&mut self) -> Option<Box<dyn Editor>> {
        Some(Box::new(face::Face::new(self.meters.clone())))
    }
}

af2_plugin::export!(Cutroom);

#[cfg(test)]
mod tests {
    use super::*;
    use af2_plugin::host::Loaded;
    use af2_plugin::Event;
    use cutroom_dsp::chain::PRESETS;

    fn defaults() -> Vec<af2_plugin::abi::Event> {
        Cutroom::params()
            .iter()
            .map(|q| Event { offset: 0, kind: EventKind::Param { id: q.id, value: q.default } }.to_raw())
            .collect()
    }

    #[test]
    fn ids_are_unique_and_in_order() {
        let p = Cutroom::params();
        for (i, q) in p.iter().enumerate() {
            assert_eq!(q.id as usize, i, "{}", q.name);
        }
    }

    #[test]
    fn defaults_are_the_london_voicing() {
        let mut s = ChainSettings::voiced(Voicing::WestCoast65);
        for q in Cutroom::params() {
            apply(&mut s, q.id, q.default);
        }
        let london = ChainSettings::voiced(Voicing::London65);
        assert_eq!(values_for(&s), values_for(&london));
    }

    #[test]
    fn every_preset_survives_the_round_trip_through_parameters() {
        for (p, name) in PRESETS {
            let want = ChainSettings::preset(p);
            // Start from the other chain, so every value has to come through.
            let mut got = ChainSettings::voiced(match want.voicing {
                Voicing::WestCoast65 => Voicing::London65,
                Voicing::London65 => Voicing::WestCoast65,
            });
            for (id, v) in values_for(&want) {
                apply(&mut got, id, v);
            }
            assert_eq!(values_for(&got), values_for(&want), "{name}");
            // Every value fits its parameter's range.
            let params = Cutroom::params();
            for (id, v) in values_for(&want) {
                let q = &params[id as usize];
                assert!(v >= q.min && v <= q.max, "{name}: {} = {v}", q.name);
            }
        }
    }

    #[test]
    fn it_loads_runs_and_reports_latency() {
        let p = unsafe { Loaded::from_entry(af2_plugin_entry) }.unwrap();
        assert_eq!(p.param_text(id::HISS, -90.0), "Off");
        assert_eq!(p.param_text(id::CHAIN, 0.0), "West Coast '65");
        let mut i = p.create().unwrap();
        assert!(i.prepare(48_000.0, 512));
        let mut l: Vec<f32> = (0..512).map(|k| 0.5 * (k as f32 * 0.05).sin()).collect();
        let mut r = l.clone();
        assert!(i.process(&mut [&mut l, &mut r], &defaults(), &Default::default()));
        assert!(l.iter().chain(&r).all(|v| v.is_finite()));
        for _ in 0..40 {
            let mut l: Vec<f32> = (0..512).map(|k| 0.5 * (k as f32 * 0.05).sin()).collect();
            let mut r = l.clone();
            assert!(i.process(&mut [&mut l, &mut r], &[], &Default::default()));
            let peak = l.iter().fold(0f32, |m, v| m.max(v.abs()));
            assert!(peak < 1.2, "{peak}");
        }
    }

    #[test]
    fn its_panel_draws_and_switches_the_chain() {
        use af2_plugin::abi;
        use af2_plugin::editor::{commands, Command};
        let p = unsafe { Loaded::from_entry(af2_plugin_entry) }.unwrap();
        assert!(p.info().has_editor);
        let mut i = p.create().unwrap();
        assert!(i.prepare(48_000.0, 512));
        let mut ed = i.create_editor().expect("a panel");
        let size = ed.size().unwrap();
        assert_eq!((size.width, size.height), (face::W, face::H));
        let values: Vec<f32> = Cutroom::params().iter().map(|q| q.default).collect();
        let frame = |flags: u32, x: f32, y: f32| abi::EditorInput {
            size: 0,
            flags: flags | abi::INPUT_HAS_PRESS,
            pointer_x: x,
            pointer_y: y,
            press_x: x,
            press_y: y,
            drag_x: 0.0,
            drag_y: 0.0,
            wheel_x: 0.0,
            wheel_y: 0.0,
            scale: 1.0,
            time: 1.0,
            values: values.as_ptr(),
            value_count: values.len() as u32,
            host: std::ptr::null_mut(),
            measure_text: None,
        };
        let f = ed.draw(&frame(0, 0.0, 0.0)).unwrap();
        let texts: Vec<String> = commands(f.commands)
            .filter_map(|c| match c {
                Command::Text { text, .. } => Some(text.to_string()),
                _ => None,
            })
            .collect();
        for want in ["CUTROOM", "PROGRAM EQUALIZER", "CUTTING LIMITER", "GAIN REDUCTION", "OUTPUT"] {
            assert!(texts.iter().any(|t| t == want), "{want} missing");
        }
        // A click on the West Coast side of the selector sets the chain.
        let (x, y) = (face::W / 2.0 - 118.0, 106.0);
        let down = abi::INPUT_HOVER | abi::INPUT_DOWN | abi::INPUT_PRESSED;
        ed.draw(&frame(down, x, y)).unwrap();
        let up = ed.draw(&frame(abi::INPUT_HOVER | abi::INPUT_RELEASED, x, y)).unwrap().edits.to_vec();
        assert!(up.iter().any(|e| e.kind == abi::EDIT_SET && e.id == id::CHAIN && e.value == 0.0), "{up:?}");
    }

    #[test]
    fn reported_latency_matches_an_impulse() {
        // Everything but the tape and limiter bypassed, flutter off: the
        // impulse should come out where the plug-in says.
        let mut c = Cutroom::new();
        c.prepare(48_000.0, 4096);
        let mut s = ChainSettings::voiced(Voicing::London65);
        s.bypass.eq = true;
        s.bypass.cut = true;
        s.tape.flutter = 0.0;
        s.tape.drive_db = 0.0;
        s.cutting.input_db = -20.0;
        c.set = s;
        c.chain = Chain::new(48_000.0, OVERSAMPLE, s);
        let lat = c.latency() as usize;
        let mut peak_at = 0;
        let mut peak = 0.0;
        for n in 0..2048 {
            let x = if n == 0 { 0.5 } else { 0.0 };
            let y = c.chain.tick([x, x])[0].abs();
            if y > peak {
                peak = y;
                peak_at = n;
            }
        }
        assert!((peak_at as i64 - lat as i64).abs() <= 2, "peak at {peak_at}, reported {lat}");
    }
}
