//! The whole transfer chain, its two voicings and the starting presets.

use crate::biquad::db_to_gain;
use crate::chamber::{Chamber, ChamberSettings};
use crate::cut::{CutSettings, CuttingStage, Format, Lathe};
use crate::eq::{EqSettings, ProgramEq};
use crate::space::{Space, SpaceSettings};
use crate::limiter::{CuttingLimiter, CuttingSettings, Link, OperatingTime, VariMu, VariMuSettings};
use crate::tape::{Machine, Speed, Tape, TapeSettings};

/// Which studio system the chain is voiced after.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Voicing {
    /// Hollywood, mid-1960s: mono-first and loud, a variable-mu limiter.
    WestCoast65,
    /// London, mid-1960s: a cutting-room peak limiter, a smoother top.
    London65,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Preset {
    WestCoastSingle,
    WestCoastAlbum,
    LondonMono,
    LondonStereo,
    // Styles after producers and engineers. Original names only: mastering
    // leans a record toward a sound, it cannot recreate an arrangement,
    // a room or a mix.
    /// Dense, loud mono for AM radio (after Phil Spector's singles).
    DenseMono45,
    /// Smooth mono album, layered detail kept (after Brian Wilson's mid-60s albums).
    PocketSymphonyMono,
    /// Light-touch London stereo for strings and brass (after George Martin's arrangements).
    OrchestralLondon,
    /// Flat, wide, hi-fi 1970 Hollywood stereo (after Stephen Desper's own account of
    /// cutting Sunflower).
    WideHollywoodStereo,
    /// The same, with the Space stage left neutral, to run ahead of the
    /// separate Ambit plug-in so the widening does not stack.
    WideHollywoodForAmbit,
}

pub const PRESETS: [(Preset, &str); 9] = [
    (Preset::WestCoastSingle, "West Coast single"),
    (Preset::WestCoastAlbum, "West Coast album"),
    (Preset::LondonMono, "London mono"),
    (Preset::LondonStereo, "London stereo"),
    (Preset::DenseMono45, "Dense mono 45"),
    (Preset::PocketSymphonyMono, "Pocket symphony mono"),
    (Preset::OrchestralLondon, "Orchestral London"),
    (Preset::WideHollywoodStereo, "Wide Hollywood stereo"),
    (Preset::WideHollywoodForAmbit, "Wide Hollywood for Ambit"),
];

#[derive(Clone, Copy, Debug, PartialEq)]
#[derive(Default)]
pub struct Bypass {
    pub tape: bool,
    pub eq: bool,
    pub limiter: bool,
    pub cut: bool,
    pub chamber: bool,
}


#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ChainSettings {
    pub voicing: Voicing,
    pub tape: TapeSettings,
    pub eq: EqSettings,
    /// Used when the voicing is West Coast '65.
    pub vari_mu: VariMuSettings,
    /// Used when the voicing is London '65.
    pub cutting: CuttingSettings,
    pub cut: CutSettings,
    /// Mid-side width; neutral unless a preset or the user sets it.
    pub space: SpaceSettings,
    /// Echo chamber on a send and return; off unless a preset or the user
    /// raises the return.
    pub chamber: ChamberSettings,
    pub bypass: Bypass,
    pub mono_out: bool,
    pub trim_db: f64,
}

impl ChainSettings {
    /// The voicing's own defaults for every stage.
    pub fn voiced(v: Voicing) -> ChainSettings {
        match v {
            Voicing::WestCoast65 => ChainSettings {
                voicing: v,
                tape: TapeSettings { machine: Machine::UsValve, speed: Speed::Ips15, drive_db: 4.0, flutter: 1.0, hiss_db: None, bump_db: 1.5 },
                eq: EqSettings {
                    low_freq: 2,
                    low_boost: 2.0,
                    low_cut: 1.0,
                    high_freq: 2,
                    high_boost: 2.5,
                    bandwidth: 6.0,
                    cut_freq: 2,
                    high_cut: 0.0,
                    valve: 0.4,
                },
                vari_mu: VariMuSettings { input_db: 0.0, threshold_db: -12.0, time: 1, link: Link::LeftRight, output_db: 8.5 },
                cutting: CuttingSettings::default(),
                cut: CutSettings { format: Format::Lp, lathe: Lathe::Commercial, mono_below: Some(1), hf_limit_db: 0.0, playback: false },
                space: SpaceSettings::default(),
                // A big, long, lacquered-concrete room, ready on the return but off.
                chamber: ChamberSettings { return_level: 0.0, decay_s: 2.6, predelay_ms: 40.0, tone_hz: 5_000.0 },
                bypass: Bypass::default(),
                mono_out: false,
                trim_db: 0.0,
            },
            Voicing::London65 => ChainSettings {
                voicing: v,
                tape: TapeSettings { machine: Machine::UkValve, speed: Speed::Ips15, drive_db: 2.0, flutter: 0.8, hiss_db: None, bump_db: 1.0 },
                eq: EqSettings {
                    low_freq: 3,
                    low_boost: 1.0,
                    low_cut: 0.0,
                    high_freq: 4,
                    high_boost: 1.0,
                    bandwidth: 7.0,
                    cut_freq: 1,
                    high_cut: 2.0,
                    valve: 0.3,
                },
                vari_mu: VariMuSettings::default(),
                cutting: CuttingSettings {
                    input_db: 2.0,
                    operating: OperatingTime::Slow,
                    recovery: 2,
                    weighting: 2,
                    link: Link::LeftRight,
                    output_db: 2.0,
                },
                cut: CutSettings { format: Format::Lp, lathe: Lathe::HiFi, mono_below: Some(2), hf_limit_db: 0.0, playback: false },
                space: SpaceSettings::default(),
                // A small tiled room fed through a tape delay: shorter and brighter.
                chamber: ChamberSettings { return_level: 0.0, decay_s: 1.6, predelay_ms: 30.0, tone_hz: 5_500.0 },
                bypass: Bypass::default(),
                mono_out: false,
                trim_db: 0.0,
            },
        }
    }

    pub fn preset(p: Preset) -> ChainSettings {
        match p {
            Preset::WideHollywoodForAmbit => {
                let mut s = Self::preset(Preset::WideHollywoodStereo);
                s.space = SpaceSettings::default();
                s
            }
            Preset::WestCoastSingle => {
                let mut s = Self::voiced(Voicing::WestCoast65);
                s.mono_out = true;
                s.cut.format = Format::Single;
                s.vari_mu.threshold_db = -14.0;
                s.vari_mu.output_db = 9.0;
                s.eq.high_freq = 1;
                s.eq.high_boost = 3.5;
                s.chamber.return_level = 0.08;
                s.chamber.decay_s = 2.4;
                s
            }
            Preset::WestCoastAlbum => {
                let mut s = Self::voiced(Voicing::WestCoast65);
                s.cut.mono_below = Some(1);
                s.chamber.return_level = 0.10;
                s.chamber.decay_s = 2.8;
                s
            }
            Preset::LondonMono => {
                let mut s = Self::voiced(Voicing::London65);
                s.mono_out = true;
                s.cutting.operating = OperatingTime::Slow;
                s.eq.high_cut = 3.0;
                s
            }
            Preset::LondonStereo => {
                let mut s = Self::voiced(Voicing::London65);
                s.cutting.link = Link::MidSide;
                s.cut.mono_below = Some(2);
                s
            }
            Preset::DenseMono45 => {
                // Everything pushed into one block of midrange: hot tape,
                // a hard-working limiter, a broad upper-mid lift, 45 level.
                let mut s = Self::voiced(Voicing::WestCoast65);
                s.mono_out = true;
                s.cut.format = Format::Single;
                s.cut.mono_below = Some(2);
                s.tape.drive_db = 6.0;
                s.eq.low_freq = 2;
                s.eq.low_boost = 2.0;
                s.eq.low_cut = 2.0;
                s.eq.high_freq = 0;
                s.eq.high_boost = 3.0;
                s.eq.bandwidth = 9.0;
                s.eq.valve = 0.6;
                s.vari_mu.threshold_db = -16.0;
                s.vari_mu.time = 2;
                s.vari_mu.output_db = 10.0;
                // The chamber as "glue" (Larry Levine: the echo "enhanced the
                // melding of the wall of sound, but it didn't create it"):
                // plenty of a small, dark plaster room sitting right behind
                // the music. Next to no pre-delay, since Spector said he used
                // little tape echo; dark, for 12-inch speakers and ribbon mics.
                s.chamber = ChamberSettings { return_level: 0.25, decay_s: 1.8, predelay_ms: 8.0, tone_hz: 3_500.0 };
                s
            }
            Preset::PocketSymphonyMono => {
                // Mono, album level, a slow smooth limiter so the layers
                // stay apart, a tight low end and a gentle air lift.
                let mut s = Self::voiced(Voicing::WestCoast65);
                s.mono_out = true;
                s.tape.drive_db = 3.0;
                s.eq.low_freq = 3;
                s.eq.low_boost = 1.5;
                s.eq.low_cut = 1.0;
                s.eq.high_freq = 4;
                s.eq.high_boost = 1.5;
                s.eq.bandwidth = 8.0;
                s.vari_mu.threshold_db = -10.0;
                s.vari_mu.time = 3;
                s.vari_mu.output_db = 7.0;
                // Less room than the wall of sound, and clearer. Wilson moved
                // vocals off Capitol's chambers for Western's, put reverb on
                // chosen parts (the timpani) rather than the whole band, and
                // his Columbia vocals were cut dry. A lighter return with a
                // little pre-delay keeps the layers in front of the room.
                s.chamber = ChamberSettings { return_level: 0.10, decay_s: 1.6, predelay_ms: 25.0, tone_hz: 5_000.0 };
                s
            }
            Preset::OrchestralLondon => {
                // Stereo with room to breathe: light, slow peak control,
                // long recovery, a soft top and bass in mono below 70 Hz.
                let mut s = Self::voiced(Voicing::London65);
                s.cutting.input_db = 0.0;
                s.cutting.operating = OperatingTime::Slow;
                s.cutting.recovery = 4;
                s.cutting.weighting = 1;
                s.cutting.output_db = 4.0;
                s.cut.mono_below = Some(1);
                s.eq.high_freq = 5;
                s.eq.high_boost = 1.0;
                s.eq.bandwidth = 9.0;
                s.eq.high_cut = 1.0;
                s.eq.low_boost = 0.5;
                s.tape.drive_db = 1.0;
                s.chamber.return_level = 0.10;
                s
            }
            Preset::WideHollywoodStereo => {
                // Desper, on his own Sunflower (1970) cut: groove response
                // "30 to 15k within a dB", "solid bass ... below 40 Hz",
                // cut on a Neumann lathe for a "high fidelity" sound rather
                // than the Scully's "more commercial" one, and against the
                // reissue habit of "adding top-end". So: flat top, stereo
                // bass down to 30 Hz, light slow limiting, clean 30 ips tape,
                // mid and side limited apart to keep the spatial content.
                let mut s = Self::voiced(Voicing::WestCoast65);
                s.tape.machine = Machine::UsTransistor;
                s.cut.lathe = Lathe::HiFi;
                s.tape.speed = Speed::Ips30;
                s.tape.drive_db = 1.5;
                s.tape.flutter = 0.4;
                s.tape.bump_db = 1.0;
                s.vari_mu.link = Link::MidSide;
                s.vari_mu.threshold_db = -10.0;
                s.vari_mu.time = 3;
                s.vari_mu.output_db = 4.5;
                s.cut.mono_below = Some(0);
                s.cut.hf_limit_db = 3.0;
                s.eq.low_freq = 1;
                s.eq.low_boost = 1.0;
                s.eq.low_cut = 0.0;
                s.eq.high_boost = 0.0;
                s.eq.high_cut = 0.0;
                s.eq.valve = 0.2;
                // Width above 250 Hz, with a touch of air on the side only, so
                // the stereo opens out while the mono sum and the bass stay
                // exactly as they were (his "separation and spatial content").
                s.space = SpaceSettings { width: 1.35, width_above_hz: 250.0, side_air_db: 1.0 };
                // Only a little room, and no darker or brighter than the mix.
                s.chamber = ChamberSettings { return_level: 0.06, decay_s: 2.0, predelay_ms: 25.0, tone_hz: 7_000.0 };
                s
            }
        }
    }
}

/// The four stages in order. Both limiters are kept ready so the voicing
/// can switch without allocating.
pub struct Chain {
    set: ChainSettings,
    rate: f64,
    oversample: usize,
    tape: Tape,
    eq: ProgramEq,
    vari_mu: VariMu,
    cutting: CuttingLimiter,
    space: Space,
    chamber: Chamber,
    cut: CuttingStage,
}

impl Chain {
    pub fn new(rate: f64, oversample: usize, set: ChainSettings) -> Chain {
        Chain {
            set,
            rate,
            oversample,
            tape: Tape::new(rate, oversample, set.tape),
            eq: ProgramEq::new(rate, set.eq),
            vari_mu: VariMu::new(rate, oversample, Self::with_drive(set).0),
            cutting: CuttingLimiter::new(rate, oversample, Self::with_drive(set).1),
            space: Space::new(rate, set.space),
            chamber: Chamber::new(rate, set.chamber),
            cut: CuttingStage::new(rate, set.cut),
        }
    }

    /// The format's extra drive goes into the limiter input.
    fn with_drive(s: ChainSettings) -> (VariMuSettings, CuttingSettings) {
        let d = s.cut.format.drive_db();
        let mut v = s.vari_mu;
        v.input_db += d;
        let mut c = s.cutting;
        c.input_db += d;
        (v, c)
    }

    pub fn settings(&self) -> ChainSettings {
        self.set
    }

    /// How many samples late the output is: the tape's transport delay plus
    /// the oversampling filters of the tape and limiter stages.
    pub fn latency(&self) -> usize {
        let os = crate::oversample::Oversampler::new(self.oversample).latency();
        let tape = if self.set.bypass.tape { 0 } else { (crate::tape::BASE_DELAY_S * self.rate).round() as usize + os };
        let lim = if self.set.bypass.limiter { 0 } else { os };
        tape + lim
    }

    pub fn set(&mut self, s: ChainSettings) {
        let (v, c) = Self::with_drive(s);
        self.tape.set(s.tape);
        self.eq.set(s.eq);
        self.vari_mu.set(v);
        self.cutting.set(c);
        self.space.set(s.space);
        self.chamber.set(s.chamber);
        self.cut.set(s.cut);
        self.set = s;
    }

    pub fn reset(&mut self) {
        self.tape.reset();
        self.eq.reset();
        self.vari_mu.reset();
        self.cutting.reset();
        self.space.reset();
        self.chamber.reset();
        self.cut.reset();
    }

    /// The limiter's gain reduction in the last frame, dB.
    pub fn gain_reduction_db(&self) -> f64 {
        match self.set.voicing {
            Voicing::WestCoast65 => self.vari_mu.gain_reduction_db(),
            Voicing::London65 => self.cutting.gain_reduction_db(),
        }
    }

    pub fn hf_reduction_db(&self) -> f64 {
        self.cut.hf_reduction_db()
    }

    #[inline]
    pub fn tick(&mut self, frame: [f64; 2]) -> [f64; 2] {
        let b = self.set.bypass;
        let mut x = frame;
        if !b.tape {
            x = self.tape.tick(x);
        }
        if !b.eq {
            x = self.eq.tick(x);
        }
        // The chamber returns ahead of the limiter, as it did at the desk,
        // so the limiter rides the room along with the music.
        if !b.chamber && !self.set.chamber.is_neutral() {
            x = self.chamber.tick(x);
        }
        if !b.limiter {
            x = match self.set.voicing {
                Voicing::WestCoast65 => self.vari_mu.tick(x),
                Voicing::London65 => self.cutting.tick(x),
            };
        }
        if !self.set.space.is_neutral() {
            x = self.space.tick(x);
        }
        if !b.cut {
            x = self.cut.tick(x);
        }
        if self.set.mono_out {
            let m = (x[0] + x[1]) * 0.5;
            x = [m, m];
        }
        let t = db_to_gain(self.set.trim_db);
        [x[0] * t, x[1] * t]
    }

    /// Processes planar stereo buffers in place.
    pub fn process(&mut self, left: &mut [f32], right: &mut [f32]) {
        for (l, r) in left.iter_mut().zip(right.iter_mut()) {
            let y = self.tick([*l as f64, *r as f64]);
            *l = y[0] as f32;
            *r = y[1] as f32;
        }
    }
}
