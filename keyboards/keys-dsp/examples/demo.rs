//! Plays a short original piece on each instrument, and one with all five.
//! cargo run --release -p keys-dsp --example demo -- <output folder>
use keys_dsp::*;
use std::io::Write;

const SR: f32 = 48_000.0;
type Audio = Vec<[f32; 2]>;

#[derive(Clone, Copy)]
enum Ev { On(u8, f32), Off(u8), Ctl(Control) }

#[derive(Default)]
struct Part { ev: Vec<(f32, Ev)> }

impl Part {
    fn note(&mut self, beat: f32, n: u8, len: f32, vel: f32) -> &mut Self {
        self.ev.push((beat, Ev::On(n, vel)));
        self.ev.push((beat + len, Ev::Off(n)));
        self
    }
    fn chord(&mut self, beat: f32, ns: &[u8], len: f32, vel: f32) -> &mut Self {
        for (i, n) in ns.iter().enumerate() {
            self.note(beat + i as f32 * 0.012, *n, len, vel * (1.0 - 0.04 * ((i * 7) % 3) as f32));
        }
        self
    }
    fn ctl(&mut self, beat: f32, c: Control) -> &mut Self {
        self.ev.push((beat, Ev::Ctl(c)));
        self
    }
    /// Space-separated steps: a MIDI note, `.` for a rest, `-` to hold; `!` accents.
    fn line(&mut self, start: f32, step: f32, text: &str, vel: f32, gate: f32) -> &mut Self {
        let s: Vec<&str> = text.split_whitespace().collect();
        for (i, t) in s.iter().enumerate() {
            if *t == "." || *t == "-" { continue; }
            let hold = s[i + 1..].iter().take_while(|x| **x == "-").count() as f32;
            let loud = if t.ends_with('!') { 0.2 } else { 0.0 };
            let n = t.trim_end_matches('!').parse().unwrap();
            self.note(start + i as f32 * step, n, (hold + gate) * step, (vel + loud).min(1.0));
        }
        self
    }
    fn play<E: Engine>(&self, preset: &str, tweaks: &[(&str, f32)], bpm: f32, beats: f32) -> Audio {
        let preset = E::INFO.presets.iter().find(|p| p.name == preset).expect(preset);
        let mut v = E::INFO.preset_values(preset);
        for (id, x) in tweaks { v[E::INFO.index(id).expect(id)] = *x; }
        let mut ev: Vec<(usize, Ev)> = self.ev.iter().map(|(b, e)| (((b * 60.0 / bpm + 0.3) * SR) as usize, *e)).collect();
        // Releases go first when a note repeats at once.
        ev.sort_by_key(|(t, e)| (*t, matches!(e, Ev::On(..))));
        let mut e = E::new(SR);
        let end = ((beats * 60.0 / bpm + 0.3) * SR) as usize;
        let mut out = Vec::with_capacity(end);
        let (mut at, mut next) = (0, 0);
        let (mut l, mut r) = ([0.0; BLOCK], [0.0; BLOCK]);
        while at < end {
            while next < ev.len() && ev[next].0 <= at {
                match ev[next].1 { Ev::On(n, v) => e.note_on(n, v), Ev::Off(n) => e.note_off(n), Ev::Ctl(c) => e.control(c) }
                next += 1;
            }
            let n = ev.get(next).map_or(BLOCK, |x| (x.0 - at).min(BLOCK));
            e.set_params(&v);
            e.render(&mut l[..n], &mut r[..n]);
            out.extend((0..n).map(|i| [l[i], r[i]]));
            at += n;
        }
        out
    }
}

fn add(to: &mut Audio, from: &Audio, gain: f32, pan: f32) {
    if to.len() < from.len() { to.resize(from.len(), [0.0; 2]); }
    let (gl, gr) = (gain * (1.0 - pan).min(1.0), gain * (1.0 + pan).min(1.0));
    for (t, f) in to.iter_mut().zip(from) { t[0] += f[0] * gl; t[1] += f[1] * gr; }
}

fn save(dir: &str, name: &str, mut a: Audio) {
    let peak = a.iter().flatten().fold(0.0f32, |m, x| m.max(x.abs()));
    let fade = (0.4 * SR) as usize;
    let n = a.len();
    for (i, s) in a.iter_mut().enumerate() {
        let g = 0.84 / peak * ((n - i) as f32 / fade as f32).min(1.0);
        s[0] *= g; s[1] *= g;
    }
    let bytes = (n * 6) as u32;
    let mut w: Vec<u8> = Vec::new();
    w.extend(b"RIFF"); w.extend((36 + bytes).to_le_bytes()); w.extend(b"WAVEfmt ");
    w.extend(16u32.to_le_bytes()); w.extend(1u16.to_le_bytes()); w.extend(2u16.to_le_bytes());
    w.extend((SR as u32).to_le_bytes()); w.extend((SR as u32 * 6).to_le_bytes());
    w.extend(6u16.to_le_bytes()); w.extend(24u16.to_le_bytes());
    w.extend(b"data"); w.extend(bytes.to_le_bytes());
    for x in a.iter().flatten() { w.extend(&((x * 8_388_607.0) as i32).to_le_bytes()[..3]); }
    std::fs::File::create(format!("{dir}/{name}.wav")).unwrap().write_all(&w).unwrap();
    println!("{name}: {:.1} s, peak before levelling {:.1} dB", n as f32 / SR, 20.0 * peak.log10());
}

fn main() {
    let dir = std::env::args().nth(1).unwrap_or(".".into());
    std::fs::create_dir_all(&dir).unwrap();

    // Organ: a slow blues shuffle with a speed-up on the rotary.
    let mut o = Part::default();
    for (bar, ch) in [[53u8, 57, 63], [53, 57, 63], [51, 56, 58], [53, 57, 63]].iter().enumerate() {
        let b = bar as f32 * 4.0;
        o.chord(b, ch, 1.3, 0.8).chord(b + 1.66, ch, 0.3, 0.9).chord(b + 2.66, ch, 0.9, 0.8);
    }
    o.line(0.0, 1.0 / 3.0, ". . . . . 72! - 75 . 77 - 75 72! - 70 . 72 - . . 65 68 69 72", 0.8, 0.9);
    o.line(8.0, 1.0 / 3.0, "77! - 75 77 - 80 . 79 77 75 - 72 77! - - - - - 81! - - - - -", 0.9, 0.95);
    o.ctl(10.0, Control::Wheel(1.0)).ctl(15.0, Control::Wheel(0.0));
    o.chord(16.0, &[41, 53, 57, 60, 63, 69, 77], 3.5, 0.9);
    let organ = o.play::<organ::Organ>("Jazz trio 888", &[("drive", 4.0)], 104.0, 22.0);
    save(&dir, "1 Tonewheel Organ", organ);
    // Mono: bass line, then a gliding lead over it.
    let bass = "33! . 33 45 . 31 33 . 36! . 38 . 31 . 32 . ";
    let mut b = Part::default();
    b.line(0.0, 0.25, &bass.repeat(5), 0.8, 0.8);
    let mut lead = Part::default();
    lead.line(8.0, 0.25, "69 - - - - - 67 69 72 - - - 74 - 76 - 79 - - - 76 - 74 72 74 - - - 72 - 69 - 67 - - - 69 - - - 69 - - - - - - -", 0.8, 1.02);
    lead.ctl(16.5, Control::Wheel(0.0));
    for i in 0..8 { lead.ctl(17.0 + i as f32 * 0.15, Control::Wheel(i as f32 * 0.07)); }
    let mut m = b.play::<mono::Mono>("Rubber funk bass", &[], 100.0, 23.0);
    for s in m.iter_mut() { s[0] *= 0.85; s[1] *= 0.85; }
    let l = lead.play::<mono::Mono>("Soaring lead", &[("range3", 0.0), ("osc3_keys", 0.0), ("wave3", 0.0), ("level3", 0.0)], 100.0, 23.0);
    add(&mut m, &l, 0.6, 0.0);
    save(&dir, "2 Ladder Mono", m);

    // Piano: pedalled ballad.
    let mut p = Part::default();
    let bars: [(&[u8], &str); 5] = [
        (&[36, 48], "55 60 64 67 72 67 64 60"), (&[33, 45], "52 57 60 64 71 64 60 57"),
        (&[29, 41], "53 57 60 65 69 65 60 57"), (&[31, 43], "50 55 59 62 67 62 59 55"), (&[36, 43], "52 55 60 64 67 72 76 79"),
    ];
    for (i, (low, arp)) in bars.iter().enumerate() {
        let t = i as f32 * 4.0;
        p.ctl(t + 0.06, Control::Pedal(true)).ctl(t + 3.97, Control::Pedal(false));
        p.chord(t, low, 3.8, 0.55).line(t, 0.5, arp, 0.42, 0.9);
    }
    p.line(0.0, 0.5, ". . 76 - - 79 76 74 72 - - - 76 - 74 72 69 - - - 72 - 74 76 74! - - - - - 71 - 84! - - - - - - -", 0.66, 1.0);
    p.ctl(20.0, Control::Pedal(true)).chord(20.0, &[24, 36, 55, 64, 72, 84], 4.0, 0.72);
    save(&dir, "3 Grand piano", p.play::<grand::Grand>("Studio grand", &[], 84.0, 26.0));

    // String machine: slow chords.
    let mut s = Part::default();
    for (i, c) in [[45u8, 60, 64, 69, 76], [41, 60, 65, 69, 77], [48, 55, 64, 72, 79], [43, 59, 62, 71, 79], [45, 60, 64, 72, 81]].iter().enumerate() {
        s.chord(i as f32 * 4.0, c, 3.9, 0.8);
    }
    save(&dir, "4 String Machine", s.play::<strings::Strings>("String section", &[("crescendo", 4.5), ("sustain", 6.5), ("contrabass", 1.0)], 76.0, 24.0));

    // Clav: a sixteenth-note groove, then the same with auto wah.
    let riff = "40! . 52 50 . 52 . 47 50! . 47 45 . 47 40 43 40! . 52 50 . 55 . 57 55! 52 . 50 47 . 45 43 ";
    let top = ". . . . 64! . . 62 . . 64 . . . . . . . . . 67! . 64 . . . 62! . . . . . ";
    let mut c = Part::default();
    c.line(0.0, 0.25, &riff.repeat(2), 0.68, 0.7).line(0.0, 0.25, &top.repeat(2), 0.7, 0.5).note(16.0, 40, 1.5, 0.9).note(16.0, 52, 1.5, 0.9);
    let mut x = c.play::<clav::Clav>("Bright strut", &[], 102.0, 18.0);
    let w = c.play::<clav::Clav>("Auto wah", &[("phaser", 3.0)], 102.0, 20.0);
    x.extend(w);
    save(&dir, "5 Funk Clav", x);

    // All five together.
    let (bpm, len) = (96.0, 36.0);
    let roots = [33u8, 29, 36, 31, 33, 29, 31, 33];
    let chords: [[u8; 4]; 8] = [[57, 60, 64, 67], [57, 60, 65, 69], [55, 60, 64, 67], [55, 59, 62, 67], [57, 60, 64, 67], [57, 60, 65, 69], [55, 59, 62, 65], [57, 60, 64, 69]];
    let (mut ba, mut pi, mut st, mut cl, mut or, mut le) = (Part::default(), Part::default(), Part::default(), Part::default(), Part::default(), Part::default());
    for (i, (r, ch)) in roots.iter().zip(&chords).enumerate() {
        let t = i as f32 * 4.0;
        ba.line(t, 0.25, &format!("{r}! - . {r} . . {} . {r}! . . {} . {} {} .", r + 12, r + 7, r + 10, r + 12), 0.8, 0.85);
        pi.ctl(t + 0.05, Control::Pedal(true)).ctl(t + 3.9, Control::Pedal(false));
        pi.chord(t, &[r + 12, ch[0], ch[1], ch[2], ch[3]], 1.4, 0.68).chord(t + 2.5, &ch[1..], 1.2, 0.58);
        if i >= 2 { cl.line(t, 0.25, &format!("{a}! . {b} . . {b} {c} . {a}! {a} . {b} . {c} . {a}", a = ch[0] - 12, b = ch[1], c = ch[2] - 12), 0.66, 0.55); }
        if i >= 2 { or.chord(t, &ch[..3], 3.9, 0.7); }
        if i >= 4 { st.chord(t, &[ch[0], ch[1] + 12, ch[2] + 12, ch[3] + 12], 3.95, 0.8); }
    }
    le.line(16.0, 0.25, "76 - - - 79 - 76 74 72 - - - 74 - 72 69 72 - - - - - 69 - 77 - 76 - 74 - 72 - 74 - - - 71 - 74 - 79 - - - 77 - 74 - 76 - - - - - - - 81 - - - - - - -", 0.8, 1.02);
    or.ctl(14.0, Control::Wheel(1.0));
    for (pt, ns) in [(&mut ba, &[33u8][..]), (&mut pi, &[33, 45, 57, 64, 69]), (&mut st, &[57, 69, 76]), (&mut or, &[57, 64, 69]), (&mut cl, &[45, 57])] {
        pt.chord(32.0, ns, 2.5, 0.75);
    }
    let mut mix = ba.play::<mono::Mono>("Fat bass", &[("cutoff", 260.0)], bpm, len);
    for s in mix.iter_mut() { s[0] *= 0.62; s[1] *= 0.62; }
    add(&mut mix, &pi.play::<grand::Grand>("Bright pop grand", &[], bpm, len), 1.0, 0.0);
    add(&mut mix, &cl.play::<clav::Clav>("Auto wah", &[], bpm, len), 0.75, 0.35);
    add(&mut mix, &or.play::<organ::Organ>("Gospel swell", &[("rotor", 2.0)], bpm, len), 0.3, -0.3);
    add(&mut mix, &st.play::<strings::Strings>("High violins", &[("viola", 1.0)], bpm, len), 0.6, 0.0);
    add(&mut mix, &le.play::<mono::Mono>("Soaring lead", &[], bpm, len), 0.32, 0.1);
    save(&dir, "6 All five together", mix);
}
