//! Renders a file (or a built-in test program) through every preset.
//!
//!     cargo run --release --example render -- [input.wav] [out_dir] [preset name]
//!
//! Writes `dry.wav` and one WAV per preset into `out_dir` (default `renders`).
//! With a preset name (e.g. "Pocket symphony mono", "West Coast 65 defaults"),
//! renders only that one.

use std::fs::{self, File};
use std::io::{BufReader, BufWriter};
use std::path::PathBuf;

use cutroom_dsp::chain::{Chain, ChainSettings, Voicing, PRESETS};
use cutroom_dsp::wav::{self, Audio};
use cutroom_dsp::Noise;

/// About 12 s of drums, bass, chords and bright hats, so every stage has
/// something to work on.
fn test_program(rate: u32) -> Audio {
    let r = rate as f64;
    let n = (12.0 * r) as usize;
    let tau = std::f64::consts::TAU;
    let mut noise = Noise::new(42);
    let mut hp = 0.0;
    let (mut l, mut rr) = (Vec::with_capacity(n), Vec::with_capacity(n));
    let beat = 60.0 / 120.0;
    let chords = [[220.0, 277.18, 329.63], [196.0, 246.94, 293.66], [174.61, 220.0, 261.63], [196.0, 246.94, 311.13]];
    let bass = [55.0, 49.0, 43.65, 49.0];
    for i in 0..n {
        let t = i as f64 / r;
        let bar = ((t / (4.0 * beat)) as usize) % 4;
        let tb = t % beat;
        let kick = if ((t / beat) as usize).is_multiple_of(2) {
            (-tb * 18.0).exp() * (tau * (45.0 + 80.0 * (-tb * 40.0).exp()) * tb).sin()
        } else {
            0.0
        };
        let snare = if ((t / beat) as usize) % 2 == 1 { (-tb * 22.0).exp() * noise.sample() * 0.5 } else { 0.0 };
        let th = t % (beat / 2.0);
        let w = noise.sample();
        hp = 0.6 * hp + 0.4 * w;
        let hat = (-th * 60.0).exp() * (w - hp) * 0.35;
        let b = 0.35 * (tau * bass[bar] * t).sin() + 0.08 * (tau * 2.0 * bass[bar] * t).sin();
        let mut ch = 0.0;
        for f in chords[bar] {
            let saw = 2.0 * ((t * f) % 1.0) - 1.0;
            ch += 0.06 * saw;
        }
        let swell = 0.6 + 0.4 * (tau * 0.125 * t).sin();
        let mid = 0.7 * kick + 0.35 * snare + 0.6 * b;
        l.push((mid + ch * swell + hat * 0.6) as f32 * 0.8);
        rr.push((mid + ch * swell * 0.7 + hat) as f32 * 0.8);
    }
    Audio { rate, channels: vec![l, rr] }
}

fn main() -> std::io::Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (input, out_dir) = match args.as_slice() {
        [] => (None, PathBuf::from("renders")),
        [a] if a.ends_with(".wav") => (Some(PathBuf::from(a)), PathBuf::from("renders")),
        [a] => (None, PathBuf::from(a)),
        [a, b, ..] => (Some(PathBuf::from(a)), PathBuf::from(b)),
    };
    let mut dry = match &input {
        Some(p) => wav::read(BufReader::new(File::open(p)?))?,
        None => test_program(48_000),
    };
    if dry.channels.len() == 1 {
        dry.channels.push(dry.channels[0].clone());
    }
    dry.channels.truncate(2);
    fs::create_dir_all(&out_dir)?;
    wav::write(BufWriter::new(File::create(out_dir.join("dry.wav"))?), &dry)?;

    let only = args.get(2).map(|s| s.to_lowercase().replace('\'', ""));
    let mut all: Vec<(String, ChainSettings)> =
        PRESETS.iter().map(|(p, n)| (n.to_string(), ChainSettings::preset(*p))).collect();
    all.push(("West Coast 65 defaults".into(), ChainSettings::voiced(Voicing::WestCoast65)));
    all.push(("London 65 defaults".into(), ChainSettings::voiced(Voicing::London65)));
    let rms = |c: &[Vec<f32>]| {
        let n = c.iter().map(|x| x.len()).sum::<usize>().max(1);
        let e: f64 = c.iter().flatten().map(|v| (*v as f64) * (*v as f64)).sum();
        10.0 * (e / n as f64).max(1e-12).log10()
    };
    println!("{:28} rms {:6.1} dBFS", "dry.wav", rms(&dry.channels));
    for (name, settings) in all {
        if only.as_ref().is_some_and(|o| *o != name.to_lowercase()) {
            continue;
        }
        let mut chain = Chain::new(dry.rate as f64, 2, settings);
        let mut l = dry.channels[0].clone();
        let mut r = dry.channels[1].clone();
        let mut max_gr = 0.0f64;
        let mut max_hf = 0.0f64;
        for (a, b) in l.iter_mut().zip(r.iter_mut()) {
            let y = chain.tick([*a as f64, *b as f64]);
            *a = y[0] as f32;
            *b = y[1] as f32;
            max_gr = max_gr.max(chain.gain_reduction_db());
            max_hf = max_hf.max(chain.hf_reduction_db());
        }
        let peak = l.iter().chain(&r).fold(0.0f32, |m, v| m.max(v.abs()));
        let level = rms(&[l.clone(), r.clone()]);
        let file = format!("{}.wav", name.to_lowercase().replace(' ', "-"));
        wav::write(BufWriter::new(File::create(out_dir.join(&file))?), &Audio { rate: dry.rate, channels: vec![l, r] })?;
        println!(
            "{file:28} rms {level:6.1} dBFS, peak {:6.1} dBFS, limiter up to {max_gr:4.1} dB, HF limiter up to {max_hf:4.1} dB",
            20.0 * (peak.max(1e-9) as f64).log10()
        );
    }
    Ok(())
}
