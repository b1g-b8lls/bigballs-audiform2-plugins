//! The engine as a whole: the right notes come out, in time, and nothing
//! upsets it.

use descant_dsp::*;

const RATE: f32 = 44_100.0;

fn only(steps: &[i32]) -> Settings {
    let mut s = Settings { dry_db: -200.0, drift: 0.0, body: 0.0, lowest: 0.0, ..Settings::default() };
    for (i, v) in s.voices.iter_mut().enumerate() {
        *v = Voice { on: i < steps.len(), steps: steps.get(i).copied().unwrap_or(0), level_db: 0.0, pan: 0.0, cents: 0.0, delay_ms: 0.0 };
    }
    s
}

fn hz(note: i32) -> f32 {
    440.0 * 2f32.powf((note - 69) as f32 / 12.0)
}

/// Plucked notes of eight overtones each, starting at `at` seconds.
fn chord(notes: &[i32], rate: f32, seconds: f32, at: f32) -> Vec<f32> {
    (0..(rate * seconds) as usize)
        .map(|i| {
            let t = i as f32 / rate - at;
            if t < 0.0 {
                return 0.0;
            }
            notes.iter().flat_map(|&n| (1..=8).map(move |h| (n, h as f32))).map(|(n, h)| 0.1 / h * (-t * (0.8 + 0.3 * h)).exp() * (std::f32::consts::TAU * hz(n) * h * t + h).sin()).sum()
        })
        .collect()
}

fn run(e: &mut Engine, x: &[f32], block: usize) -> (Vec<f32>, Vec<f32>) {
    let (mut l, mut r) = (x.to_vec(), x.to_vec());
    l.chunks_mut(block).zip(r.chunks_mut(block)).for_each(|(l, r)| e.process(l, r));
    (l, r)
}

/// Loudness of one frequency over the last third of `x`, in dB.
fn level(x: &[f32], f: f32, rate: f32) -> f32 {
    let x = &x[x.len() * 2 / 3..];
    let (mut a, mut b) = (0.0f64, 0.0f64);
    for (i, v) in x.iter().enumerate() {
        let w = 0.5 - 0.5 * (std::f64::consts::TAU * i as f64 / x.len() as f64).cos();
        let p = std::f64::consts::TAU * f as f64 * i as f64 / rate as f64;
        a += *v as f64 * w * p.cos();
        b += *v as f64 * w * p.sin();
    }
    (20.0 * ((a * a + b * b).sqrt() / x.len() as f64 * 4.0).max(1e-9).log10()) as f32
}

#[test]
fn a_chord_moves_within_the_key() {
    // C E G, a third up in C: E G B. A plain shifter would play E G sharp B.
    for rate in [44_100.0, 48_000.0, 96_000.0] {
        let mut e = Engine::new(rate, only(&[2]));
        let (l, _) = run(&mut e, &chord(&[60, 64, 67], rate, 1.5, 0.1), 512);
        for n in [64, 67, 71] {
            assert!(level(&l, hz(n), rate) > -34.0, "{rate}: note {n} at {}", level(&l, hz(n), rate));
        }
        for n in [60, 68, 70] {
            assert!(level(&l, hz(n), rate) < -60.0, "{rate}: note {n} at {}", level(&l, hz(n), rate));
        }
        assert_eq!(e.heard().input & (1 << 60 | 1 << 64 | 1 << 67), 1 << 60 | 1 << 64 | 1 << 67);
    }
}

#[test]
fn a_fixed_third_ignores_the_key() {
    let mut e = Engine::new(RATE, Settings { scale: Scale::FixedMajor, ..only(&[2]) });
    let (l, _) = run(&mut e, &chord(&[60, 64, 67], RATE, 1.5, 0.1), 512);
    assert!(level(&l, hz(68), RATE) > -34.0 && level(&l, hz(67), RATE) < -60.0);
}

#[test]
fn melody_mode_leaves_the_chord_alone() {
    // A seventh below B is C; nothing else of the chord may be doubled.
    let mut e = Engine::new(RATE, Settings { melody: true, ..only(&[-1]) });
    let (l, _) = run(&mut e, &chord(&[52, 55, 60, 69], RATE, 1.5, 0.1), 512);
    assert!(level(&l, hz(67), RATE) > -34.0);
    for n in [50, 53, 59] {
        assert!(level(&l, hz(n), RATE) < -50.0, "note {n} at {}", level(&l, hz(n), RATE));
    }
}

#[test]
fn notes_below_the_lowest_get_no_harmony() {
    let mut e = Engine::new(RATE, Settings { lowest: 55.0, ..only(&[2]) });
    let (l, _) = run(&mut e, &chord(&[45, 62], RATE, 1.5, 0.1), 512);
    assert!(level(&l, hz(65), RATE) > -34.0);
    assert!(level(&l, hz(48), RATE) < -50.0);
}

#[test]
fn the_dry_sound_passes_untouched_and_the_attack_lines_up() {
    let x = chord(&[60, 64, 67], RATE, 1.0, 0.3);
    for speed in [Speed::Live, Speed::Studio] {
        let mut e = Engine::new(RATE, Settings { dry_db: 0.0, speed, ..only(&[]) });
        let late = e.latency();
        let (l, r) = run(&mut e, &x, 333);
        for i in late..l.len() {
            assert!((l[i] - x[i - late]).abs() < 1e-6 && l[i] == r[i]);
        }
        let mut e = Engine::new(RATE, Settings { speed, ..only(&[2]) });
        let (l, _) = run(&mut e, &x, 333);
        let energy = |from: f32, to: f32| l[late + (from * RATE) as usize..late + (to * RATE) as usize].iter().map(|v| v * v).sum::<f32>() / (to - from);
        assert!(energy(0.305, 0.325) > 100.0 * energy(0.27, 0.295), "{speed:?}: {} {}", energy(0.305, 0.325), energy(0.27, 0.295));
    }
}

#[test]
fn block_size_does_not_matter() {
    let x = chord(&[57, 60, 64, 72], RATE, 0.6, 0.05);
    let s = Settings::default();
    let (a, _) = run(&mut Engine::new(RATE, s), &x, 4096);
    for b in [1, 64, 1000] {
        assert_eq!(a, run(&mut Engine::new(RATE, s), &x, b).0);
    }
}

#[test]
fn bad_input_changes_and_silence_do_no_harm() {
    let mut e = Engine::new(RATE, only(&[2, 4, -3, 7]));
    let mut x = chord(&[60, 64, 67], RATE, 0.5, 0.0);
    x[5000] = f32::NAN;
    x[9000] = f32::INFINITY;
    x[9001] = 1e9;
    run(&mut e, &x, 256);
    for speed in [Speed::Live, Speed::Studio, Speed::Live] {
        e.set(Settings { speed, scale: Scale::HarmonicMinor, key: 9, ..only(&[-9, 9]) });
        let (l, r) = run(&mut e, &chord(&[30, 99, 64], RATE, 0.5, 0.0), 256);
        assert!(l.iter().chain(&r).all(|v| v.is_finite() && v.abs() < 8.0));
    }
    let (l, _) = run(&mut e, &vec![0.0; 44_100], 256);
    assert!(l[22_050..].iter().all(|v| *v == 0.0));
}

#[test]
fn bypass_is_the_delayed_input() {
    let x = chord(&[60, 64], RATE, 0.5, 0.0);
    let mut e = Engine::new(RATE, Settings { bypass: true, output_db: -9.0, ..only(&[2]) });
    let late = e.latency();
    let (l, _) = run(&mut e, &x, 256);
    assert!((late..l.len()).all(|i| (l[i] - x[i - late]).abs() < 1e-6));
}
