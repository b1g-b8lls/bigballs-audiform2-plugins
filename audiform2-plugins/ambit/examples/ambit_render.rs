//! Runs a WAV file through Ambit offline.
//!
//!     cargo run --release -p ambit --example ambit_render -- in.wav out.wav [preset name]
//!
//! A four-channel file is read as front L, front R, rear L, rear R: the
//! patents' four-bus form, where the front pair passes through and only the
//! rear pair's difference feeds the processing. The output is stereo.

use ambit::PRESETS;
use cutroom_dsp::ambit::Ambit;
use cutroom_dsp::wav;

fn main() -> std::io::Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (inp, out) = (&args[0], &args[1]);
    let name = args.get(2).map(String::as_str).unwrap_or("Hollywood matrix");
    let (_, set, _) = PRESETS.iter().find(|(n, _, _)| n.eq_ignore_ascii_case(name)).expect("no such preset");
    let mut a = wav::read(std::fs::File::open(inp)?)?;
    if a.channels.len() == 4 {
        let mut amb = Ambit::new(a.rate as f64, *set);
        let n = a.channels[0].len();
        let (mut ol, mut or) = (Vec::with_capacity(n), Vec::with_capacity(n));
        for i in 0..n {
            let ch = |k: usize| a.channels[k][i] as f64;
            let y = amb.tick_quad([ch(0), ch(1)], [ch(2), ch(3)]);
            ol.push(y[0] as f32);
            or.push(y[1] as f32);
        }
        let out_audio = wav::Audio { rate: a.rate, channels: vec![ol, or] };
        wav::write(std::fs::File::create(out)?, &out_audio)?;
        println!("{name}: four-bus input folded to stereo, alarm {}, clip {}", amb.alarm(), amb.clip());
        return Ok(());
    }
    assert_eq!(a.channels.len(), 2, "stereo or four-channel input only");
    // How often the input alone already trips the phase warning.
    let mut base = Ambit::new(a.rate as f64, cutroom_dsp::ambit::AmbitSettings { space: 0.0, ..*set });
    let mut base_warn = 0usize;
    let mut base_ratio = 0.0;
    for (x, y) in a.channels[0].iter().zip(&a.channels[1]) {
        base.tick([*x as f64, *y as f64]);
        base_warn += (base.phase_warning() >= 1.0) as usize;
        base_ratio += base.ratio_db().max(-40.0);
    }
    let mut amb = Ambit::new(a.rate as f64, *set);
    let (l, r) = a.channels.split_at_mut(1);
    let (mut ratio, mut n, mut warn, mut peak) = (0.0, 0, 0usize, 0f32);
    for (x, y) in l[0].iter_mut().zip(r[0].iter_mut()) {
        let o = amb.tick([*x as f64, *y as f64]);
        *x = o[0] as f32;
        *y = o[1] as f32;
        ratio += amb.ratio_db().max(-40.0);
        n += 1;
        warn += (amb.phase_warning() >= 1.0) as usize;
        peak = peak.max(x.abs()).max(y.abs());
    }
    wav::write(std::fs::File::create(out)?, &a)?;
    println!(
        "{name}: mean side/mid {:.1} dB (input {:.1}), peak {:.1} dBFS, phase lamp on {:.2}% of the time (input alone {:.2}%)",
        ratio / n as f64,
        base_ratio / n as f64,
        20.0 * peak.max(1e-9).log10(),
        100.0 * warn as f64 / n as f64,
        100.0 * base_warn as f64 / n as f64
    );
    println!("  alarm latched {}, clip {}", amb.alarm(), amb.clip());
    Ok(())
}
