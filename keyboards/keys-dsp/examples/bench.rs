//! How much of one CPU core each instrument needs, as a percentage of real time.
//! cargo run --release -p keys-dsp --example bench
use keys_dsp::*;
use std::time::Instant;

fn run<E: Engine>(notes: &[u8], values: &[(&str, f32)]) {
    let t = Instant::now();
    let mut e = E::new(48_000.0);
    let load = t.elapsed();
    let mut v = E::INFO.defaults();
    for (id, x) in values {
        v[E::INFO.index(id).unwrap()] = *x;
    }
    e.set_params(&v);
    e.control(Control::Pedal(true));
    for n in notes {
        e.note_on(*n, 0.9);
    }
    let (mut l, mut r) = ([0.0; BLOCK], [0.0; BLOCK]);
    let (t, mut worst) = (Instant::now(), 0.0f64);
    for _ in 0..3000 {
        let b = Instant::now();
        e.set_params(&v);
        e.render(&mut l, &mut r);
        worst = worst.max(b.elapsed().as_secs_f64());
    }
    let real = 3000.0 * BLOCK as f64 / 48_000.0;
    println!("{:<26} {:>2} notes  {:5.1}% of a core, loads in {:.0} ms", E::INFO.name, notes.len(), t.elapsed().as_secs_f64() / real * 100.0, load.as_secs_f64() * 1000.0);
}

fn main() {
    let ten: Vec<u8> = (0..10).map(|i| 40 + i * 4).collect();
    let many: Vec<u8> = (0..40).map(|i| 30 + i).collect();
    run::<organ::Organ>(&ten, &[("room", 5.0)]);
    run::<mono::Mono>(&[40], &[("room", 5.0)]);
    run::<grand::Grand>(&ten, &[("room", 5.0)]);
    run::<grand::Grand>(&many, &[("room", 5.0)]);
    run::<grand::Grand>(&many, &[("room", 5.0), ("model", 1.0)]);
    run::<grand::Grand>(&many, &[("room", 5.0), ("model", 3.0)]);
    run::<strings::Strings>(&ten, &[("room", 5.0), ("phaser", 5.0)]);
    run::<clav::Clav>(&ten, &[("room", 5.0), ("phaser", 5.0), ("wah", 2.0)]);
}
