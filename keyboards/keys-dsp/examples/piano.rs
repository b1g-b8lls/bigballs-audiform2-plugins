//! piano <part.txt: start end key velocity> <seconds> [piano.bin for the chosen model]: reads "extra hold in
//! seconds, then every parameter" from stdin and writes stereo f32 at 44.1 kHz. For voicing against a recording.
use keys_dsp::{grand::*, measured::Piano, *};
use std::io::Write;
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let sr = 44_100.0;
    let total = (a[2].parse::<f32>().unwrap() * sr) as usize;
    let part: Vec<Vec<f32>> = std::fs::read_to_string(&a[1]).unwrap().lines()
        .map(|l| l.split_whitespace().map(|x| x.parse().unwrap()).collect()).collect();
    let mut line = String::new();
    std::io::stdin().read_line(&mut line).unwrap();
    let v: Vec<f32> = line.split_whitespace().map(|x| x.parse().unwrap()).collect();
    let hold = v[0];
    // Anything left off keeps its default.
    let mut all = Grand::INFO.defaults();
    all[..v.len() - 1].copy_from_slice(&v[1..]);
    let v = &all[..];
    let mut ev = vec![];
    for p in &part {
        // Held longer, but let go before the same key comes again.
        let next = part.iter().filter(|q| q[2] == p[2] && q[0] > p[0]).map(|q| q[0] - 0.01).fold(f32::MAX, f32::min);
        ev.push(((p[0] * sr) as usize, 1, p[2] as u8, p[3]));
        ev.push((((p[1] + hold).min(next.max(p[0] + 0.05)) * sr) as usize, 0, p[2] as u8, 0.0));
    }
    ev.sort_by_key(|e| (e.0, e.1));
    let mut e = Grand::new(sr);
    e.set_params(v);
    if let Some(f) = a.get(3) {
        e.replace(v[0] as usize, Box::leak(Box::new(Piano::load(std::fs::read(f).unwrap().leak()))));
    }
    let (mut at, mut k, mut out) = (0, 0, Vec::with_capacity(total * 8));
    while at < total {
        while k < ev.len() && ev[k].0 <= at {
            if ev[k].1 == 1 { e.note_on(ev[k].2, ev[k].3) } else { e.note_off(ev[k].2) }
            k += 1;
        }
        let n = ev.get(k).map_or(BLOCK, |x| x.0 - at).clamp(1, BLOCK).min(total - at);
        let (mut l, mut r) = ([0.0f32; BLOCK], [0.0f32; BLOCK]);
        e.render(&mut l[..n], &mut r[..n]);
        for i in 0..n { out.extend(l[i].to_le_bytes()); out.extend(r[i].to_le_bytes()); }
        at += n;
    }
    std::io::stdout().write_all(&out).unwrap();
}
