use keys_dsp::*;

fn play<E: Engine>(sr: f32, values: &[f32], notes: &[u8], vel: f32, held: f32, total: f32) -> Vec<[f32; 2]> {
    let mut e = E::new(sr);
    e.set_params(values);
    let (mut l, mut r) = ([0.0; BLOCK], [0.0; BLOCK]);
    for _ in 0..(sr * 0.5) as usize / BLOCK {
        e.render(&mut l, &mut r);
    }
    notes.iter().for_each(|n| e.note_on(*n, vel));
    let (stop, blocks) = ((held * sr) as usize / BLOCK, (total * sr) as usize / BLOCK);
    let mut out = Vec::new();
    for b in 0..blocks {
        if b == stop {
            notes.iter().for_each(|n| e.note_off(*n));
        }
        e.render(&mut l, &mut r);
        out.extend((0..BLOCK).map(|i| [l[i], r[i]]));
    }
    out
}

fn rms(a: &[[f32; 2]]) -> f32 {
    (a.iter().flatten().map(|x| x * x).sum::<f32>() / (a.len() * 2) as f32).sqrt()
}

/// Strength of one frequency, by correlating with a windowed sine.
fn level(a: &[[f32; 2]], hz: f64, sr: f64) -> f64 {
    let n = a.len() as f64;
    let (mut c, mut s) = (0.0, 0.0);
    for (i, x) in a.iter().enumerate() {
        let w = 0.5 - 0.5 * (std::f64::consts::TAU * i as f64 / n).cos();
        let p = std::f64::consts::TAU * hz * i as f64 / sr;
        let m = (x[0] + x[1]) as f64 * 0.5 * w;
        c += m * p.cos();
        s += m * p.sin();
    }
    (c * c + s * s).sqrt() * 4.0 / n
}

/// The pitch near `hz`, in cents away from it.
fn cents_off(a: &[[f32; 2]], hz: f64, sr: f64) -> f64 {
    (-60..=60).map(|c| (c as f64, level(a, hz * 2f64.powf(c as f64 / 1200.0), sr))).max_by(|a, b| a.1.total_cmp(&b.1)).unwrap().0
}

fn behaves<E: Engine>() {
    let info = E::INFO;
    let mut ids: Vec<_> = info.params.iter().map(|p| p.id).collect();
    ids.sort();
    ids.dedup();
    assert_eq!(ids.len(), info.params.len(), "{}: repeated id", info.name);
    for preset in info.presets {
        for (id, v) in preset.values {
            let p = &info.params[info.index(id).unwrap_or_else(|| panic!("{}: no {id}", info.name))];
            let ok = match p.kind {
                Kind::Knob { min, max, .. } => (min..=max).contains(v),
                Kind::Switch => *v == 0.0 || *v == 1.0,
                Kind::Choice(c) => *v >= 0.0 && *v < c.len() as f32,
                Kind::Drawbar => (0.0..=8.0).contains(v),
            };
            assert!(ok, "{} / {}: {id} = {v}", info.name, preset.name);
        }
        let v = info.preset_values(preset);
        let chord = [48, 55, 60, 64, 67, 72];
        let out = play::<E>(48_000.0, &v, &chord, 0.8, 1.5, 2.0);
        let peak = out.iter().flatten().fold(0.0f32, |m, x| m.max(x.abs()));
        assert!(out.iter().flatten().all(|x| x.is_finite()), "{} / {}", info.name, preset.name);
        println!("{:<26} {:<26} peak {:5.1} dB, level {:5.1} dB", info.name, preset.name, 20.0 * peak.log10(), 20.0 * rms(&out[..72_000]).log10());
        assert!(peak > 0.05 && peak < 1.5, "{} / {} peaks at {peak}", info.name, preset.name);
    }
}

#[test]
fn every_preset_is_valid_and_sounds() {
    behaves::<organ::Organ>();
    behaves::<mono::Mono>();
    behaves::<grand::Grand>();
    behaves::<strings::Strings>();
    behaves::<clav::Clav>();
}

fn extremes<E: Engine>() {
    for sr in [44_100.0, 96_000.0] {
        for seed in 0..12u32 {
            let mut rng = common::Rng::new(seed + 1);
            let v: Vec<f32> = E::INFO.params.iter().map(|p| {
                let x = if seed < 2 { seed as f32 } else { rng.uni() };
                match p.kind {
                    Kind::Knob { min, max, .. } => min + (max - min) * x,
                    Kind::Switch => x.round(),
                    Kind::Choice(c) => (x * (c.len() - 1) as f32).round(),
                    Kind::Drawbar => (x * 8.0).round(),
                }
            }).collect();
            let notes: Vec<u8> = (0..128).step_by(3).collect();
            let out = play::<E>(sr, &v, &notes, 1.0, 0.3, 0.5);
            assert!(out.iter().flatten().all(|x| x.is_finite() && x.abs() < 200.0), "{} at {sr}, seed {seed}", E::INFO.name);
        }
    }
}

#[test]
fn nothing_blows_up_at_extreme_settings() {
    extremes::<organ::Organ>();
    extremes::<mono::Mono>();
    extremes::<grand::Grand>();
    extremes::<strings::Strings>();
    extremes::<clav::Clav>();
}

fn set<E: Engine>(pairs: &[(&str, f32)]) -> Vec<f32> {
    let mut v = E::INFO.defaults();
    for (id, x) in pairs {
        v[E::INFO.index(id).unwrap()] = *x;
    }
    v
}

#[test]
fn organ_gears_and_foldback() {
    // A 440 is exact; every other wheel is within two cents of equal temperament.
    assert!((organ::wheel_hz(45) - 440.0).abs() < 1e-9);
    for w in 0..91 {
        let equal = 32.703_195_66 * 2f64.powf(w as f64 / 12.0);
        let off = 1200.0 * (organ::wheel_hz(w) / equal).log2();
        assert!(off.abs() < 2.1, "wheel {w} is {off} cents off");
    }
    assert_eq!(organ::wheel_for(0, 0), 12); // 16' folds up in the bottom octave
    assert_eq!(organ::wheel_for(60, 8), 84); // 1' folds down at the top
    assert_eq!(organ::wheel_for(24, 2), 36);
}

#[test]
fn notes_are_in_tune() {
    for note in [36u8, 48, 60, 72, 84] {
        let hz = common::note_hz(note as f32) as f64;
        let steady = |a: Vec<[f32; 2]>| cents_off(&a[9_600..57_600], hz, 48_000.0);
        let v = set::<organ::Organ>(&[("vibrato", 0.0), ("rotor", 0.0), ("perc", 0.0)]);
        let o = steady(play::<organ::Organ>(48_000.0, &v, &[note], 0.8, 2.0, 2.0));
        let v = set::<mono::Mono>(&[("level2", 0.0), ("level3", 0.0), ("range1", 3.0), ("cutoff", 4000.0)]);
        let m = steady(play::<mono::Mono>(48_000.0, &v, &[note], 0.8, 2.0, 2.0));
        let g: Vec<f64> = (0..6).map(|m| steady(play::<grand::Grand>(48_000.0, &set::<grand::Grand>(&[("model", m as f32)]), &[note], 0.6, 2.0, 2.0))).collect();
        let v = set::<strings::Strings>(&[("ensemble", 0.0), ("violin", 0.0)]);
        let s = steady(play::<strings::Strings>(48_000.0, &v, &[note], 0.8, 2.0, 2.0));
        let c = steady(play::<clav::Clav>(48_000.0, &clav::Clav::INFO.defaults(), &[note], 0.8, 2.0, 2.0));
        println!("note {note}: organ {o}, mono {m}, pianos {g:?}, strings {s}, clav {c} cents");
        assert!([o, m, s, c].iter().all(|x| x.abs() <= 5.0) && g.iter().all(|x| x.abs() <= 12.0), "note {note}");
    }
}

#[test]
fn keys_let_go() {
    fn quiet<E: Engine>(pairs: &[(&str, f32)], wait: f32) {
        let out = play::<E>(48_000.0, &set::<E>(pairs), &[48, 60], 0.8, 0.5, 0.6 + wait);
        let (on, off) = (rms(&out[12_000..24_000]), rms(&out[out.len() - 4_800..]));
        assert!(off < on * 0.003, "{}: {on} then {off}", E::INFO.name);
    }
    quiet::<organ::Organ>(&[("room", 0.0)], 0.3);
    quiet::<mono::Mono>(&[], 0.3);
    quiet::<grand::Grand>(&[("room", 0.0)], 1.0);
    quiet::<strings::Strings>(&[("room", 0.0), ("sustain", 2.0)], 1.0);
    quiet::<clav::Clav>(&[("room", 0.0)], 0.5);
}

#[test]
fn mono_plays_the_lowest_key() {
    let v = set::<mono::Mono>(&[("level2", 0.0), ("level3", 0.0), ("range1", 3.0), ("cutoff", 4000.0)]);
    let out = play::<mono::Mono>(48_000.0, &v, &[65, 48, 62], 0.8, 1.0, 1.0);
    let at = |n| level(&out[9_600..], common::note_hz(n) as f64, 48_000.0);
    assert!(at(48.0) > at(65.0) * 20.0);
}

#[test]
fn microphones() {
    let run = |pairs: &[(&str, f32)]| play::<grand::Grand>(48_000.0, &set::<grand::Grand>(pairs), &[48, 64, 79], 0.7, 1.0, 1.5);
    let plain = run(&[]);
    for model in 0..6 {
        let m = ("model", model as f32);
        let base = rms(&run(&[m]));
        for mic in 0..5 {
            for place in 0..5 {
                for far in [0.0, 10.0] {
                    let x = run(&[m, ("mic", mic as f32), ("mic_place", place as f32), ("mic_distance", far)]);
                    let gap = 20.0 * (rms(&x) / base).log10();
                    assert!(gap.abs() < 7.0, "piano {model}, mic {mic}, place {place}, distance {far}: {gap} dB");
                    if mic == 4 {
                        assert!(x.iter().all(|s| (s[0] - s[1]).abs() < 1e-4), "old mono");
                    }
                }
            }
        }
    }
    assert!(run(&[("mic", 2.0)]).iter().zip(&plain).any(|(a, b)| a != b));
}
