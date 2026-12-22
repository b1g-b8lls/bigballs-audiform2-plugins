//! Ambit: a stereo "conditioning" width processor after the method
//! published in US patents 5,412,731 (filed 1990, earliest parent 1982;
//! lapsed for unpaid maintenance fees in 1999) and 5,896,456 (filed 1995,
//! the same disclosure; long expired), so the method is public. Only the
//! patents' text is followed; no product, code or product name is used.
//!
//! The signal path, as the patents' FIG. 5 describes it:
//!
//! 1. The difference signal L - R is taken from the input.
//! 2. It is high-passed at about 300 Hz with an 18 dB/octave slope, so the
//!    low end gets no comb filtering.
//! 3. It goes through an adjustable delay (the "dimension" control, which
//!    places virtual room boundaries "from 2 to 30 feet") and a level
//!    control (a VCA in the patent).
//! 4. Two equalisers with a 2 dB mid-band lift shape it, one centred near
//!    1.5 kHz for the left output and one near 3 kHz for the right.
//! 5. The left one is added to the left channel, the right one is
//!    subtracted from the right channel.
//!
//! The patent's automatic mode holds the output's sum and difference energy
//! near a set ratio with adjustable rise and fall times. A comparator with
//! a threshold control turns the processing off when the input is
//! effectively mono. A detector warns when the difference peak comes within
//! about 2 dB of the sum peak; past it, a latched alarm can cut the
//! processing until reset. A clip detector latches a lamp. All are here.
//!
//! The four-bus form (front pair passed through, the rear pair's difference
//! feeding the conditioning path) is [`Ambit::tick_quad`].
//!
//! One extra, not in the patent: Mono Guard gives both outputs the same
//! (averaged) equaliser, so the mono sum is exactly the input's.

use crate::biquad::{db_to_gain, gain_to_db, Biquad, Coeffs};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AmbitSettings {
    /// Conditioning level, 0 to 1.5. In auto mode this is the most it may use.
    pub space: f64,
    /// Distance of the virtual boundary, feet: sets the conditioning delay
    /// (sound travels about 1,125 ft/s, so 1 ft is about 0.89 ms).
    pub distance_ft: f64,
    /// Hold the output side-to-mid energy ratio near `target_db`.
    pub auto: bool,
    /// The auto target: output side energy relative to mid, dB.
    pub target_db: f64,
    /// Auto ballistics: how fast the level rises and falls, seconds.
    pub rise_s: f64,
    pub fall_s: f64,
    /// Mono gate: input side energy this far below mid counts as mono, dB.
    pub gate_db: f64,
    /// Latch an alarm and cut the processing once the side peak passes the
    /// mid peak (a mono fold would lose level), until reset.
    pub protect: bool,
    /// Same EQ on both outputs, so the mono sum is untouched.
    pub mono_guard: bool,
    /// Output level, dB.
    pub output_db: f64,
}

impl Default for AmbitSettings {
    fn default() -> Self {
        AmbitSettings {
            space: 0.4,
            distance_ft: 4.0,
            auto: false,
            target_db: -6.0,
            rise_s: 0.4,
            fall_s: 0.08,
            gate_db: -40.0,
            protect: false,
            mono_guard: false,
            output_db: 0.0,
        }
    }
}

pub const DISTANCE_MAX_FT: f64 = 30.0;
pub const FEET_PER_SECOND: f64 = 1_125.0;
pub const SPACE_MAX: f64 = 1.5;

#[derive(Clone)]
pub struct Ambit {
    rate: f64,
    set: AmbitSettings,
    hp: [Biquad; 2],
    line: Vec<f64>,
    pos: usize,
    delay: usize,
    eq_l: Biquad,
    eq_r: Biquad,
    // Auto mode.
    m_env: f64,
    s_env: f64,
    in_m_env: f64,
    in_s_env: f64,
    gain: f64,
    // Peak detector for the phase warning.
    m_peak: f64,
    s_peak: f64,
    env_k: f64,
    rise_k: f64,
    fall_k: f64,
    peak_rel: f64,
    alarm: bool,
    clip: bool,
    in_m_peak: f64,
    in_s_peak: f64,
    /// Samples in a row that the processing alone pushed the side past the mid.
    over_run: usize,
    over_hold: usize,
}

impl Ambit {
    pub fn new(rate: f64, set: AmbitSettings) -> Ambit {
        let k = |s: f64| 1.0 - (-1.0 / (s * rate)).exp();
        let mut a = Ambit {
            rate,
            set,
            // 18 dB/oct Butterworth high-pass: a 2nd-order section with
            // Q 1 and a 1st-order section (a biquad with Q 0.5 here would
            // be 2nd order, so the first-order part is its own filter).
            hp: [Biquad::new(Coeffs::highpass(300.0, 1.0, rate)), Biquad::new(first_order_highpass(300.0, rate))],
            line: vec![0.0; (DISTANCE_MAX_FT / FEET_PER_SECOND * rate) as usize + 2],
            pos: 0,
            delay: 0,
            eq_l: Biquad::default(),
            eq_r: Biquad::default(),
            m_env: 0.0,
            s_env: 0.0,
            in_m_env: 0.0,
            in_s_env: 0.0,
            gain: 0.0,
            m_peak: 0.0,
            s_peak: 0.0,
            env_k: k(0.05),
            rise_k: k(0.4),
            fall_k: k(0.08),
            peak_rel: k(0.3),
            alarm: false,
            clip: false,
            in_m_peak: 0.0,
            in_s_peak: 0.0,
            over_run: 0,
            over_hold: (0.05 * rate) as usize,
        };
        a.set(set);
        a.gain = if set.auto { 0.0 } else { set.space };
        a
    }

    pub fn settings(&self) -> AmbitSettings {
        self.set
    }

    pub fn set(&mut self, set: AmbitSettings) {
        let r = self.rate;
        if set.mono_guard {
            // Both outputs get one curve, a broad lift between the two centres.
            let c = Coeffs::peak(2_100.0, 0.6, 2.0, r);
            self.eq_l.c = c;
            self.eq_r.c = c;
        } else {
            self.eq_l.c = Coeffs::peak(1_500.0, 1.0, 2.0, r);
            self.eq_r.c = Coeffs::peak(3_000.0f64.min(r * 0.4), 1.0, 2.0, r);
        }
        self.delay = ((set.distance_ft.clamp(0.0, DISTANCE_MAX_FT) / FEET_PER_SECOND * r).round() as usize).min(self.line.len() - 1);
        let k = |s: f64| 1.0 - (-1.0 / (s.max(0.001) * r)).exp();
        self.rise_k = k(set.rise_s);
        self.fall_k = k(set.fall_s);
        self.set = set;
    }

    pub fn reset(&mut self) {
        self.hp.iter_mut().for_each(Biquad::reset);
        self.eq_l.reset();
        self.eq_r.reset();
        self.line.iter_mut().for_each(|v| *v = 0.0);
        self.m_env = 0.0;
        self.s_env = 0.0;
        self.in_m_env = 0.0;
        self.in_s_env = 0.0;
        self.m_peak = 0.0;
        self.s_peak = 0.0;
        self.alarm = false;
        self.clip = false;
        self.in_m_peak = 0.0;
        self.in_s_peak = 0.0;
        self.over_run = 0;
    }

    /// The latched alarm: the side peak passed the mid peak with Protect on.
    pub fn alarm(&self) -> bool {
        self.alarm
    }

    /// The latched clip lamp: an output sample reached full scale.
    pub fn clip(&self) -> bool {
        self.clip
    }

    /// The reset switch: clears both latches.
    pub fn reset_alarms(&mut self) {
        self.alarm = false;
        self.clip = false;
    }

    /// The conditioning level in use now (moves in auto mode).
    pub fn gain(&self) -> f64 {
        self.gain
    }

    /// Output side energy relative to mid, dB.
    pub fn ratio_db(&self) -> f64 {
        gain_to_db((self.s_env / self.m_env.max(1e-12)).sqrt())
    }

    /// 0 when safe, 0..1 as the side peak comes within 2 dB of the mid
    /// peak, above 1 once it passes it (a mono fold would cancel).
    pub fn phase_warning(&self) -> f64 {
        if self.m_peak < 1e-6 {
            return 0.0;
        }
        let d = gain_to_db(self.s_peak.max(1e-9) / self.m_peak);
        ((d + 2.0) / 2.0).max(0.0)
    }

    #[inline]
    pub fn tick(&mut self, frame: [f64; 2]) -> [f64; 2] {
        self.run(frame, frame)
    }

    /// The four-bus form: the front pair passes through, the rear pair's
    /// difference feeds the conditioning. Returns the two outputs.
    #[inline]
    pub fn tick_quad(&mut self, front: [f64; 2], rear: [f64; 2]) -> [f64; 2] {
        self.run([front[0] + rear[0], front[1] + rear[1]], rear)
    }

    #[inline]
    fn run(&mut self, frame: [f64; 2], source: [f64; 2]) -> [f64; 2] {
        let [l, r] = frame;
        let m_in = (source[0] + source[1]) * 0.5;
        let s_in = (source[0] - source[1]) * 0.5;

        // The conditioning signal: difference, high-pass, delay.
        let h0 = self.hp[0].tick(source[0] - source[1]);
        let h = self.hp[1].tick(h0);
        let len = self.line.len();
        self.line[self.pos] = h;
        let d = self.line[(self.pos + len - self.delay) % len];
        self.pos = (self.pos + 1) % len;

        // Mono gate: no conditioning for (near) mono input.
        self.in_m_env += (m_in * m_in - self.in_m_env) * self.env_k;
        self.in_s_env += (s_in * s_in - self.in_s_env) * self.env_k;
        let gate = db_to_gain(self.set.gate_db.clamp(-80.0, 0.0));
        let mono = self.in_s_env < self.in_m_env * gate || self.in_m_env + self.in_s_env < 1e-10;

        let ceiling = if self.alarm { 0.0 } else { self.set.space.clamp(0.0, SPACE_MAX) };
        if self.set.auto {
            let want = if mono {
                0.0
            } else if self.ratio_db() < self.set.target_db && self.phase_warning() < 0.5 {
                ceiling
            } else {
                0.0
            };
            let k = if want > self.gain { self.rise_k } else { self.fall_k };
            self.gain += (want - self.gain) * k;
        } else {
            let want = if mono { 0.0 } else { ceiling };
            self.gain += (want - self.gain) * self.env_k;
        }

        let c = d * self.gain * 0.5;
        let ol = l + self.eq_l.tick(c);
        let or = r - self.eq_r.tick(c);
        let g = db_to_gain(self.set.output_db);
        let (ol, or) = (ol * g, or * g);

        // Detectors on the output.
        let m = (ol + or) * 0.5;
        let s = (ol - or) * 0.5;
        self.m_env += (m * m - self.m_env) * self.env_k;
        self.s_env += (s * s - self.s_env) * self.env_k;
        self.m_peak = if m.abs() > self.m_peak { m.abs() } else { self.m_peak + (m.abs() - self.m_peak) * self.peak_rel };
        self.s_peak = if s.abs() > self.s_peak { s.abs() } else { self.s_peak + (s.abs() - self.s_peak) * self.peak_rel };
        // Latch only on what the processing caused: the output's side passes
        // its mid for 50 ms while the input's own side stays below its mid.
        let (am, as_) = (m_in.abs(), s_in.abs());
        self.in_m_peak = if am > self.in_m_peak { am } else { self.in_m_peak + (am - self.in_m_peak) * self.peak_rel };
        self.in_s_peak = if as_ > self.in_s_peak { as_ } else { self.in_s_peak + (as_ - self.in_s_peak) * self.peak_rel };
        let input_over = self.in_s_peak >= self.in_m_peak;
        if self.set.protect && self.gain > 0.05 && self.phase_warning() > 1.0 && !input_over {
            self.over_run += 1;
            if self.over_run >= self.over_hold {
                self.alarm = true;
            }
        } else {
            self.over_run = 0;
        }
        if ol.abs() >= 1.0 || or.abs() >= 1.0 {
            self.clip = true;
        }
        [ol, or]
    }

    pub fn process(&mut self, left: &mut [f32], right: &mut [f32]) {
        for (l, r) in left.iter_mut().zip(right.iter_mut()) {
            let y = self.tick([*l as f64, *r as f64]);
            *l = y[0] as f32;
            *r = y[1] as f32;
        }
    }
}

/// A first-order high-pass as a biquad (bilinear transform).
fn first_order_highpass(freq: f64, rate: f64) -> Coeffs {
    let k = (std::f64::consts::PI * freq / rate).tan();
    let n = 1.0 / (1.0 + k);
    Coeffs { b0: n, b1: -n, b2: 0.0, a1: (k - 1.0) * n, a2: 0.0 }
}
