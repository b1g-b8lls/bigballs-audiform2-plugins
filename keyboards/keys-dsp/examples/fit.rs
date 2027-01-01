//! fit <part.txt: start gap key> <seconds>: for each stdin line "hold p0 p1 ...", mono f32 at 44.1 kHz on stdout.
use keys_dsp::{mono::Mono, *};
use std::io::{BufRead, Write};
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let sr = 44_100.0;
    let total = (a[2].parse::<f32>().unwrap() * sr) as usize;
    let part: Vec<Vec<f32>> = std::fs::read_to_string(&a[1]).unwrap().lines()
        .map(|l| l.split_whitespace().map(|x| x.parse().unwrap()).collect()).collect();
    for line in std::io::stdin().lock().lines() {
        let v: Vec<f32> = line.unwrap().split_whitespace().map(|x| x.parse().unwrap()).collect();
        let mut ev = vec![];
        for p in &part {
            ev.push(((p[0] * sr) as usize, true, p[2] as u8));
            ev.push((((p[0] + v[0].min(p[1] - 0.01)) * sr) as usize, false, p[2] as u8));
        }
        ev.sort();
        let mut e = Mono::new(sr);
        e.set_params(&v[1..]);
        let (mut at, mut k, mut out) = (0, 0, Vec::with_capacity(total * 4));
        while at < total {
            while k < ev.len() && ev[k].0 <= at { if ev[k].1 { e.note_on(ev[k].2, 0.8) } else { e.note_off(ev[k].2) } k += 1; }
            let n = ev.get(k).map_or(BLOCK, |x| x.0 - at).clamp(1, BLOCK).min(total - at);
            let (mut l, mut r) = ([0.0f32; BLOCK], [0.0f32; BLOCK]);
            e.render(&mut l[..n], &mut r[..n]);
            for i in 0..n { out.extend(((l[i] + r[i]) * 0.5).to_le_bytes()); }
            at += n;
        }
        let mut o = std::io::stdout().lock();
        o.write_all(&out).unwrap();
        o.flush().unwrap();
    }
}
