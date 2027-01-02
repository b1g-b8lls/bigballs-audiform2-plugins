//! Runs a WAV file through the engine, to hear or measure it:
//!
//!     cargo run --release -p descant --example render -- in.wav out.wav [name=value ...]
//!
//! `preset=Glee club` starts from a preset; give it first. Other names: key scale melody lowest body tone drift dry harmony live, and
//! v1=steps[,dB[,pan[,cents[,ms]]]] to v4. Voices left out are off.

use cutroom_dsp::wav;
use descant_dsp::*;

fn main() -> std::io::Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut a = wav::read(std::fs::File::open(&args[0])?)?;
    if a.channels.len() == 1 {
        a.channels.push(a.channels[0].clone());
    }
    let mut s = Settings::default();
    s.voices.iter_mut().for_each(|v| v.on = false);
    for w in &args[2..] {
        let (k, v) = w.split_once('=').expect("name=value");
        if k == "preset" {
            s = descant::PRESETS.iter().find(|(n, _)| n.eq_ignore_ascii_case(v)).expect("no such preset").1;
            continue;
        }
        let n: Vec<f32> = v.split(',').map(|x| x.parse().expect("a number")).collect();
        match k {
            "key" => s.key = n[0] as i32,
            "scale" => s.scale = Scale::from_index(n[0] as usize),
            "melody" => s.melody = n[0] > 0.5,
            "lowest" => s.lowest = n[0],
            "body" => s.body = n[0],
            "tone" => s.tone = n[0],
            "drift" => s.drift = n[0],
            "dry" => s.dry_db = n[0],
            "harmony" => s.harmony_db = n[0],
            "live" => s.speed = if n[0] > 0.5 { Speed::Live } else { Speed::Studio },
            _ if k.starts_with('v') => {
                let at = |i: usize| n.get(i).copied().unwrap_or(0.0);
                let i: usize = k[1..].parse().expect("v1 to v4");
                s.voices[i - 1] = Voice { on: true, steps: n[0] as i32, level_db: at(1), pan: at(2), cents: at(3), delay_ms: at(4) };
            }
            _ => panic!("unknown name {k}"),
        }
    }
    let mut e = Engine::new(a.rate as f32, s);
    let n = a.channels[0].len();
    let late = e.latency();
    a.channels.iter_mut().for_each(|c| c.resize(n + late, 0.0));
    let (l, r) = a.channels.split_at_mut(1);
    let (mut worst, started) = (0.0f64, std::time::Instant::now());
    let mut last = (0, 0);
    for (i, (l, r)) in l[0].chunks_mut(256).zip(r[0].chunks_mut(256)).enumerate() {
        let t = std::time::Instant::now();
        e.process(l, r);
        worst = worst.max(t.elapsed().as_secs_f64());
        let h = e.heard();
        if std::env::var_os("NOTES").is_some() && (h.input as u64, (h.input >> 64) as u64) != last {
            last = (h.input as u64, (h.input >> 64) as u64);
            let list = |m: u128| (0..128).filter(|b| m >> b & 1 == 1).map(|b| b.to_string()).collect::<Vec<_>>().join(" ");
            println!("{:.3}\t{}\t{}", (i * 256 + 256) as f32 / a.rate as f32, list(h.input), list(h.voices[0]));
        }
    }
    let spent = started.elapsed().as_secs_f64();
    let peak = l[0].iter().chain(r[0].iter()).fold(0f32, |m, x| m.max(x.abs()));
    a.channels.iter_mut().for_each(|c| drop(c.drain(..late)));
    wav::write(std::fs::File::create(&args[1])?, &a)?;
    eprintln!(
        "{:.1}% of one core, worst 256-sample block {:.2} ms, peak {:.1} dB, likely key {:?}",
        100.0 * spent / (n as f64 / a.rate as f64), worst * 1e3, 20.0 * peak.log10(), e.likely_key()
    );
    Ok(())
}
