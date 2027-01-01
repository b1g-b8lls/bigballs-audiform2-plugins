//! match <part.txt: start end note> <seconds> <preset> <gate> : stereo f32 at 44.1 kHz on stdout.
use keys_dsp::{mono::Mono, *};
use std::io::Write;
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let sr = 44_100.0;
    let (total, gate) = ((a[2].parse::<f32>().unwrap() * sr) as usize, a[4].parse::<f32>().unwrap());
    let mut ev = vec![];
    for l in std::fs::read_to_string(&a[1]).unwrap().lines() {
        let p: Vec<f32> = l.split_whitespace().map(|x| x.parse().unwrap()).collect();
        let end = if p[1] < 0.0 { -p[1] + 0.004 } else { p[0] + (p[1] - p[0]) * gate };
        ev.push(((p[0] * sr) as usize, true, p[2] as u8));
        ev.push(((end * sr) as usize, false, p[2] as u8));
    }
    ev.sort();
    let mut e = Mono::new(sr);
    let p = Mono::INFO.presets.iter().find(|p| p.name == a[3]).expect("preset");
    e.set_params(&Mono::INFO.preset_values(p));
    let (mut at, mut k, mut out) = (0, 0, vec![]);
    while at < total {
        while k < ev.len() && ev[k].0 <= at { if ev[k].1 { e.note_on(ev[k].2, 0.8) } else { e.note_off(ev[k].2) } k += 1; }
        let n = ev.get(k).map_or(BLOCK, |x| x.0 - at).clamp(1, BLOCK);
        let (mut l, mut r) = ([0.0f32; BLOCK], [0.0f32; BLOCK]);
        e.render(&mut l[..n], &mut r[..n]);
        for i in 0..n { out.extend(l[i].to_le_bytes()); out.extend(r[i].to_le_bytes()); }
        at += n;
    }
    std::io::stdout().write_all(&out).unwrap();
}
