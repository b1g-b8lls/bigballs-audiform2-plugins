use cutroom_dsp::biquad::gain_to_db;
use cutroom_dsp::chain::{Chain, ChainSettings, PRESETS};
use cutroom_dsp::cut::{CutSettings, CuttingStage, Format};
use cutroom_dsp::eq::{EqSettings, ProgramEq};
use cutroom_dsp::limiter::{CuttingLimiter, CuttingSettings, Link, OperatingTime, VariMu, VariMuSettings};
use cutroom_dsp::oversample::Oversampler;
use cutroom_dsp::tape::{Tape, TapeSettings};
use cutroom_dsp::{Noise, Voicing};

const RATE: f64 = 48_000.0;

fn sine(freq: f64, db: f64, secs: f64) -> Vec<f64> {
    let a = 10f64.powf(db / 20.0);
    (0..(secs * RATE) as usize).map(|n| a * (std::f64::consts::TAU * freq * n as f64 / RATE).sin()).collect()
}

/// RMS of the second half, in dB.
fn rms_db(x: &[f64]) -> f64 {
    let h = &x[x.len() / 2..];
    gain_to_db((h.iter().map(|v| v * v).sum::<f64>() / h.len() as f64).sqrt())
}

fn run(mut f: impl FnMut([f64; 2]) -> [f64; 2], l: &[f64], r: &[f64]) -> (Vec<f64>, Vec<f64>) {
    let mut ol = Vec::with_capacity(l.len());
    let mut or = Vec::with_capacity(r.len());
    for (a, b) in l.iter().zip(r) {
        let y = f([*a, *b]);
        ol.push(y[0]);
        or.push(y[1]);
    }
    (ol, or)
}

#[test]
fn oversampler_passes_the_audio_band() {
    for factor in [2, 4] {
        for freq in [100.0, 1_000.0, 10_000.0] {
            let mut os = Oversampler::new(factor);
            let x = sine(freq, -6.0, 0.5);
            let y: Vec<f64> = x.iter().map(|v| os.tick(*v, |s| s)).collect();
            let d = rms_db(&y) - rms_db(&x);
            assert!(d.abs() < 0.1, "{factor}x at {freq} Hz: {d:.3} dB");
        }
    }
}

#[test]
fn eq_is_flat_with_knobs_at_zero() {
    let eq = ProgramEq::new(RATE, EqSettings { valve: 0.0, ..EqSettings::default() });
    for f in [20.0, 100.0, 1_000.0, 5_000.0, 15_000.0] {
        let total: f64 = eq.coeffs().iter().map(|c| c.response_db(f, RATE)).sum();
        assert!(total.abs() < 0.01, "{f} Hz: {total}");
    }
}

#[test]
fn eq_boost_and_cut_together_lift_with_a_dip_above() {
    let s = EqSettings { low_freq: 2, low_boost: 8.0, low_cut: 8.0, valve: 0.0, ..EqSettings::default() };
    let eq = ProgramEq::new(RATE, s);
    let at = |f: f64| -> f64 { eq.coeffs().iter().map(|c| c.response_db(f, RATE)).sum() };
    assert!(at(20.0) > 1.0, "20 Hz: {}", at(20.0));
    let dip = [80.0, 120.0, 160.0, 200.0, 300.0].iter().map(|f| at(*f)).fold(f64::MAX, f64::min);
    assert!(dip < -0.5, "dip {dip}");
    assert!(at(2_000.0).abs() < 0.3);
}

#[test]
fn tape_is_silent_on_silence_and_near_unity_when_quiet() {
    let mut t = Tape::new(RATE, 2, TapeSettings { hiss_db: None, ..TapeSettings::default() });
    for _ in 0..4_800 {
        assert_eq!(t.tick([0.0, 0.0]), [0.0, 0.0]);
    }
    let mut t = Tape::new(RATE, 2, TapeSettings { hiss_db: None, ..TapeSettings::default() });
    let x = sine(1_000.0, -30.0, 0.5);
    let (y, _) = run(|f| t.tick(f), &x, &x);
    let d = rms_db(&y) - rms_db(&x);
    assert!(d.abs() < 1.0, "{d}");
}

#[test]
fn vari_mu_leaves_quiet_signals_and_holds_loud_ones() {
    let set = VariMuSettings { threshold_db: -16.0, ..VariMuSettings::default() };
    let gr_at = |db: f64| {
        let mut l = VariMu::new(RATE, 1, set);
        let x = sine(1_000.0, db, 1.0);
        let (y, _) = run(|f| l.tick(f), &x, &x);
        rms_db(&x) - rms_db(&y)
    };
    assert!(gr_at(-40.0) < 0.3);
    let mid = gr_at(-12.0);
    let loud = gr_at(-2.0);
    assert!(mid > 1.0, "mid {mid}");
    // Rising ratio: 10 dB more input gives clearly less than 10 dB more output.
    assert!(loud - mid > 6.0, "loud {loud}, mid {mid}");
}

#[test]
fn cutting_limiter_holds_peaks_near_threshold() {
    for link in [Link::LeftRight, Link::MidSide] {
        let set = CuttingSettings { operating: OperatingTime::Fast, weighting: 0, link, ..CuttingSettings::default() };
        let mut l = CuttingLimiter::new(RATE, 1, set);
        let x = sine(1_000.0, -1.0, 1.0);
        let (y, _) = run(|f| l.tick(f), &x, &x);
        let peak = y[y.len() / 2..].iter().fold(0.0f64, |m, v| m.max(v.abs()));
        assert!(gain_to_db(peak) < -9.0, "{link:?}: peak {}", gain_to_db(peak));
    }
}

#[test]
fn elliptical_filter_monos_the_bass() {
    let set = CutSettings { mono_below: Some(2), hf_limit_db: 20.0, ..CutSettings::default() };
    let x = sine(40.0, -12.0, 1.0);
    let neg: Vec<f64> = x.iter().map(|v| -v).collect();
    let mut c = CuttingStage::new(RATE, set);
    let (l, _) = run(|f| c.tick(f), &x, &neg);
    assert!(rms_db(&x) - rms_db(&l) > 12.0, "side at 40 Hz only down {}", rms_db(&x) - rms_db(&l));
    let mut c = CuttingStage::new(RATE, set);
    let (l, _) = run(|f| c.tick(f), &x, &x);
    assert!((rms_db(&x) - rms_db(&l)).abs() < 0.2);
}

#[test]
fn hf_limiter_bites_on_treble_only() {
    let set = CutSettings { mono_below: None, hf_limit_db: 0.0, format: Format::Lp, lathe: cutroom_dsp::cut::Lathe::HiFi, playback: false };
    let down = |freq: f64| {
        let mut c = CuttingStage::new(RATE, set);
        let x = sine(freq, -4.0, 1.0);
        let (l, _) = run(|f| c.tick(f), &x, &x);
        rms_db(&x) - rms_db(&l)
    };
    assert!(down(1_000.0).abs() < 0.2, "1 kHz {}", down(1_000.0));
    assert!(down(12_000.0) > 4.0, "12 kHz {}", down(12_000.0));
}

#[test]
fn every_preset_and_voicing_stays_finite_and_bounded() {
    let mut all: Vec<ChainSettings> = PRESETS.iter().map(|(p, _)| ChainSettings::preset(*p)).collect();
    all.push(ChainSettings::voiced(Voicing::WestCoast65));
    all.push(ChainSettings::voiced(Voicing::London65));
    for s in all {
        let mut chain = Chain::new(RATE, 2, s);
        let mut n = Noise::new(7);
        let mut peak = 0.0f64;
        for i in 0..(2.0 * RATE) as usize {
            let t = i as f64 / RATE;
            let kick = (-(t % 0.5) * 30.0).exp() * (std::f64::consts::TAU * 55.0 * t).sin();
            let x = 0.6 * kick + 0.2 * n.sample();
            let y = chain.tick([x, x * 0.8]);
            assert!(y[0].is_finite() && y[1].is_finite());
            peak = peak.max(y[0].abs()).max(y[1].abs());
        }
        assert!(peak < 1.5, "{:?}: peak {peak}", s.voicing);
    }
}

#[test]
fn space_keeps_the_mono_sum_and_the_bass_and_widens_the_highs() {
    use cutroom_dsp::space::{Space, SpaceSettings};
    let set = SpaceSettings { width: 1.5, width_above_hz: 250.0, side_air_db: 2.0 };
    // A stereo mix of a 50 Hz side tone and a 3 kHz side tone over a shared mid.
    let lo = sine(50.0, -12.0, 1.0);
    let hi = sine(3_000.0, -12.0, 1.0);
    let mid = sine(440.0, -10.0, 1.0);
    let l: Vec<f64> = (0..lo.len()).map(|i| mid[i] + lo[i] + hi[i]).collect();
    let r: Vec<f64> = (0..lo.len()).map(|i| mid[i] - lo[i] - hi[i]).collect();
    let mut sp = Space::new(RATE, set);
    let (ol, or) = run(|f| sp.tick(f), &l, &r);
    for i in 0..l.len() {
        assert!(((ol[i] + or[i]) - (l[i] + r[i])).abs() < 1e-12, "mono sum changed at {i}");
    }
    let side = |a: &[f64], b: &[f64]| -> Vec<f64> { a.iter().zip(b).map(|(x, y)| (x - y) * 0.5).collect() };
    // Measure each band of the side with a narrow filter.
    let band = |x: &[f64], f: f64| {
        let mut bq = cutroom_dsp::biquad::Biquad::new(cutroom_dsp::biquad::Coeffs::peak(f, 8.0, 0.0, RATE));
        let mut bp = cutroom_dsp::biquad::Biquad::new(cutroom_dsp::biquad::Coeffs::lowpass(f * 1.3, 4.0, RATE));
        let mut hp = cutroom_dsp::biquad::Biquad::new(cutroom_dsp::biquad::Coeffs::highpass(f / 1.3, 4.0, RATE));
        let y: Vec<f64> = x.iter().map(|v| hp.tick(bp.tick(bq.tick(*v)))).collect();
        rms_db(&y)
    };
    let (si, so) = (side(&l, &r), side(&ol, &or));
    assert!((band(&so, 50.0) - band(&si, 50.0)).abs() < 1.0, "bass side moved");
    assert!(band(&so, 3_000.0) - band(&si, 3_000.0) > 3.0, "highs not wider");
}

#[test]
fn chamber_tail_decays_on_time_and_leaves_the_dry_path_alone() {
    use cutroom_dsp::chamber::{Chamber, ChamberSettings};
    for decay in [1.0, 2.5] {
        let set = ChamberSettings { return_level: 1.0, decay_s: decay, predelay_ms: 20.0, tone_hz: 6_000.0 };
        let mut ch = Chamber::new(RATE, set);
        // A burst of noise, then silence: measure the tail's energy in 50 ms windows.
        let mut noise = Noise::new(7);
        let n = (RATE * (decay * 1.5 + 0.6)) as usize;
        let burst = (RATE * 0.3) as usize;
        let wet: Vec<f64> = (0..n)
            .map(|i| {
                let x = if i < burst { noise.sample() * 0.5 } else { 0.0 };
                ch.wet(x)[0]
            })
            .collect();
        let win = (RATE * 0.05) as usize;
        let level = |at: f64| {
            let s = burst + (at * RATE) as usize;
            gain_to_db((wet[s..s + win].iter().map(|v| v * v).sum::<f64>() / win as f64).sqrt())
        };
        // The slope from 0.1 s to 0.1 s + decay/2 should be about -30 dB.
        let drop = level(0.1) - level(0.1 + decay / 2.0);
        assert!((drop - 30.0).abs() < 7.0, "decay {decay}: fell {drop:.1} dB in half the decay time");
        assert!(wet.iter().all(|v| v.is_finite() && v.abs() < 4.0));
    }
    // Return at zero: the chain is bit for bit the same as without a chamber.
    let mut s = ChainSettings::voiced(Voicing::London65);
    s.chamber.return_level = 0.0;
    let mut a = Chain::new(RATE, 2, s);
    let mut off = s;
    off.bypass.chamber = true;
    let mut b = Chain::new(RATE, 2, off);
    let x = sine(440.0, -12.0, 0.2);
    let (ya, _) = run(|f| a.tick(f), &x, &x);
    let (yb, _) = run(|f| b.tick(f), &x, &x);
    assert_eq!(ya, yb);
}

#[test]
fn chamber_return_decorrelates_left_from_right() {
    use cutroom_dsp::chamber::{Chamber, ChamberSettings};
    let mut ch = Chamber::new(RATE, ChamberSettings { return_level: 1.0, ..Default::default() });
    let mut noise = Noise::new(3);
    let (mut lr, mut ll, mut rr) = (0.0, 0.0, 0.0);
    for i in 0..(RATE * 2.0) as usize {
        let w = ch.wet(noise.sample() * 0.3);
        if i > RATE as usize {
            lr += w[0] * w[1];
            ll += w[0] * w[0];
            rr += w[1] * w[1];
        }
    }
    let corr: f64 = lr / (ll * rr).sqrt();
    assert!(corr.abs() < 0.4, "correlation {corr:.2}");
}

/// Level of `freq` in the second half of `x`, dB (Goertzel).
fn tone_db(x: &[f64], freq: f64) -> f64 {
    let h = &x[x.len() / 2..];
    let w = std::f64::consts::TAU * freq / RATE;
    let (mut s1, mut s2) = (0.0, 0.0);
    for v in h {
        let s0 = v + 2.0 * w.cos() * s1 - s2;
        s2 = s1;
        s1 = s0;
    }
    let p = s1 * s1 + s2 * s2 - 2.0 * w.cos() * s1 * s2;
    gain_to_db(2.0 * p.sqrt() / h.len() as f64)
}

#[test]
fn tape_machines_share_a_level_but_not_a_character() {
    use cutroom_dsp::tape::Machine;
    let x = sine(200.0, -8.0, 0.6);
    let mut h2 = Vec::new();
    for m in Machine::ALL {
        let set = TapeSettings { machine: m, drive_db: 6.0, flutter: 0.0, hiss_db: None, ..TapeSettings::default() };
        let mut t = Tape::new(RATE, 2, set);
        let (y, _) = run(|f| t.tick(f), &x, &x);
        let fund = tone_db(&y, 200.0);
        assert!((fund - -8.0).abs() < 1.5, "{m:?}: fundamental {fund:.1} dB");
        h2.push(tone_db(&y, 400.0) - fund);
    }
    // Valve decks: more second harmonic than the transistor deck.
    assert!(h2[0] > h2[2] + 3.0 && h2[1] > h2[2] + 3.0, "{h2:?}");
}

#[test]
fn commercial_lathe_cuts_the_deep_bass_and_hifi_keeps_it() {
    use cutroom_dsp::cut::Lathe;
    for (lathe, want_30hz) in [(Lathe::Commercial, -8.0), (Lathe::HiFi, -1.0)] {
        let set = CutSettings { mono_below: None, hf_limit_db: 40.0, lathe, ..CutSettings::default() };
        let mut c = CuttingStage::new(RATE, set);
        let x = sine(30.0, -12.0, 1.0);
        let (y, _) = run(|f| c.tick(f), &x, &x);
        let g = tone_db(&y, 30.0) + 12.0;
        match lathe {
            Lathe::Commercial => assert!(g < want_30hz, "{lathe:?}: {g:.1} dB at 30 Hz"),
            Lathe::HiFi => assert!(g > want_30hz, "{lathe:?}: {g:.1} dB at 30 Hz"),
        }
        let mut c = CuttingStage::new(RATE, set);
        let x = sine(1_000.0, -12.0, 0.3);
        let (y, _) = run(|f| c.tick(f), &x, &x);
        assert!((tone_db(&y, 1_000.0) + 12.0).abs() < 1.0);
    }
}

fn stereo_noise(secs: f64, width: f64) -> (Vec<f64>, Vec<f64>) {
    let mut a = Noise::new(11);
    let mut b = Noise::new(12);
    let n = (secs * RATE) as usize;
    let mut l = Vec::with_capacity(n);
    let mut r = Vec::with_capacity(n);
    for _ in 0..n {
        let m = a.sample() * 0.2;
        let s = b.sample() * 0.2 * width;
        l.push(m + s);
        r.push(m - s);
    }
    (l, r)
}

#[test]
fn ambit_mono_guard_keeps_the_mono_sum_exact() {
    use cutroom_dsp::ambit::{Ambit, AmbitSettings};
    let (l, r) = stereo_noise(1.0, 0.5);
    let mut a = Ambit::new(RATE, AmbitSettings { space: 1.5, distance_ft: 1.0, mono_guard: true, protect: false, ..Default::default() });
    let (ol, or) = run(|f| a.tick(f), &l, &r);
    for i in 0..l.len() {
        assert!(((ol[i] + or[i]) - (l[i] + r[i])).abs() < 1e-9);
    }
    // And without the guard the mono sum moves only a little (the two EQs differ).
    let mut a = Ambit::new(RATE, AmbitSettings { space: 1.0, mono_guard: false, protect: false, ..Default::default() });
    let (ol, or) = run(|f| a.tick(f), &l, &r);
    let err: Vec<f64> = (0..l.len()).map(|i| (ol[i] + or[i]) - (l[i] + r[i])).collect();
    let mono: Vec<f64> = (0..l.len()).map(|i| l[i] + r[i]).collect();
    let rel = rms_db(&err) - rms_db(&mono);
    assert!(rel < -18.0, "mono sum error {rel:.1} dB");
}

#[test]
fn ambit_widens_above_300_hz_leaves_bass_and_mono_alone() {
    use cutroom_dsp::ambit::{Ambit, AmbitSettings};
    let set = AmbitSettings { space: 1.0, distance_ft: 0.0, mono_guard: true, protect: false, ..Default::default() };
    for (freq, min_lift, max_lift) in [(60.0, -0.3, 0.3), (2_000.0, 3.0, 12.0)] {
        // Side-only tone (plus a little mid, so the gate stays open).
        let s = sine(freq, -12.0, 0.6);
        let m = sine(440.0, -20.0, 0.6);
        let l: Vec<f64> = s.iter().zip(&m).map(|(s, m)| m + s).collect();
        let r: Vec<f64> = s.iter().zip(&m).map(|(s, m)| m - s).collect();
        let mut a = Ambit::new(RATE, set);
        let (ol, or) = run(|f| a.tick(f), &l, &r);
        let side: Vec<f64> = ol.iter().zip(&or).map(|(a, b)| (a - b) * 0.5).collect();
        let lift = tone_db(&side, freq) + 12.0;
        assert!(lift > min_lift && lift < max_lift, "{freq} Hz: side lift {lift:.1} dB");
    }
    // Mono in, mono out, untouched.
    let x = sine(1_000.0, -12.0, 0.5);
    let mut a = Ambit::new(RATE, AmbitSettings { space: 1.5, ..Default::default() });
    let (ol, or) = run(|f| a.tick(f), &x, &x);
    assert!(ol.iter().zip(&x).all(|(a, b)| (a - b).abs() < 1e-9) && ol == or);
}

#[test]
fn ambit_auto_mode_holds_near_its_target() {
    use cutroom_dsp::ambit::{Ambit, AmbitSettings};
    let (l, r) = stereo_noise(4.0, 0.2); // a narrow mix: side about -14 dB
    let mut a = Ambit::new(RATE, AmbitSettings { space: 1.5, auto: true, target_db: -8.0, mono_guard: true, ..Default::default() });
    let mut ratios = Vec::new();
    for i in 0..l.len() {
        a.tick([l[i], r[i]]);
        if i > l.len() / 2 {
            ratios.push(a.ratio_db());
        }
    }
    let mean = ratios.iter().sum::<f64>() / ratios.len() as f64;
    assert!((mean - -8.0).abs() < 2.5, "held {mean:.1} dB against -8");
    assert!(a.phase_warning() < 1.0);
}

#[test]
fn ambit_protect_latches_and_the_quad_form_leaves_the_front_alone() {
    use cutroom_dsp::ambit::{Ambit, AmbitSettings};
    // A wide, out-of-phase-ish mix pushed hard: the side passes the mid.
    let (l, r) = stereo_noise(1.0, 0.85);
    let mut a = Ambit::new(RATE, AmbitSettings { space: 1.5, distance_ft: 0.0, protect: true, ..Default::default() });
    let _ = run(|f| a.tick(f), &l, &r);
    assert!(a.alarm(), "alarm should latch");
    // While latched the processing is cut: the output returns to the input.
    let (ol, _) = run(|f| a.tick(f), &l, &r);
    let tail = ol.len() / 2;
    assert!(ol[tail..].iter().zip(&l[tail..]).all(|(a, b)| (a - b).abs() < 1e-3));
    a.reset_alarms();
    assert!(!a.alarm());

    // Four-bus form: with a silent rear pair the front passes untouched.
    let mut q = Ambit::new(RATE, AmbitSettings { space: 1.5, protect: false, ..Default::default() });
    for i in 0..l.len() {
        let y = q.tick_quad([l[i], r[i]], [0.0, 0.0]);
        assert!((y[0] - l[i]).abs() < 1e-12 && (y[1] - r[i]).abs() < 1e-12);
    }
}
