//! Renders one held chord to raw 32-bit float stereo on stdout, for measuring.
//! probe <organ|mono|grand|strings|clav> <seconds held> <seconds total> <velocity> <notes,..> [id=value ..]
use keys_dsp::*;
use std::io::Write;

fn run<E: Engine>(a: &[String]) {
    let (hold, total, vel): (f32, f32, f32) = (a[1].parse().unwrap(), a[2].parse().unwrap(), a[3].parse().unwrap());
    let notes: Vec<u8> = a[4].split(',').map(|n| n.parse().unwrap()).collect();
    let mut v = E::INFO.defaults();
    let mut wheel = 0.0;
    for kv in &a[5..] {
        let (k, x) = kv.split_once('=').unwrap();
        let x = x.parse().unwrap();
        if k == "wheel" { wheel = x } else { v[E::INFO.index(k).expect(k)] = x }
    }
    let mut e = E::new(48_000.0);
    e.set_params(&v);
    e.control(Control::Wheel(wheel));
    let mut out = Vec::new();
    let (mut l, mut r) = ([0.0; BLOCK], [0.0; BLOCK]);
    for b in 0..(total * 1500.0) as usize {
        // Half a second of quiet first, so knobs and motors have settled.
        if b == 750 { notes.iter().for_each(|n| e.note_on(*n, vel)); }
        if b == 750 + (hold * 1500.0) as usize { notes.iter().for_each(|n| e.note_off(*n)); }
        e.set_params(&v);
        e.render(&mut l, &mut r);
        if b >= 750 {
            for i in 0..BLOCK { out.extend(l[i].to_le_bytes()); out.extend(r[i].to_le_bytes()); }
        }
    }
    std::io::stdout().write_all(&out).unwrap();
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    match a[0].as_str() {
        "organ" => run::<organ::Organ>(&a),
        "mono" => run::<mono::Mono>(&a),
        "grand" => run::<grand::Grand>(&a),
        "strings" => run::<strings::Strings>(&a),
        _ => run::<clav::Clav>(&a),
    }
}
