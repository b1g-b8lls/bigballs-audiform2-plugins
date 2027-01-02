//! Draws Descant's panel once and writes it as an SVG, to look at the face
//! without running AudiForm 2:
//!
//!     cargo run -p descant --example face_preview -- [out.svg] [preset name]
//!
//! The shown show sample readings. Open the SVG in a browser.

use std::fmt::Write as _;
use std::sync::Arc;

use af2_plugin::editor::*;
use af2_plugin::Plugin;
use descant_dsp::engine::Heard;
use descant::face::{Face, Shown};
use descant::{values_for, Descant, PRESETS};

fn unmul(c: Color32) -> (u8, u8, u8, f32) {
    let a = c.a();
    if a == 0 {
        return (0, 0, 0, 0.0);
    }
    let f = |v: u8| ((v as u32 * 255 / a as u32).min(255)) as u8;
    (f(c.r()), f(c.g()), f(c.b()), a as f32 / 255.0)
}

fn col(c: Color32) -> String {
    let (r, g, b, a) = unmul(c);
    format!("rgba({r},{g},{b},{a:.3})")
}

fn crc32(data: &[u8]) -> u32 {
    let mut c = 0xffff_ffffu32;
    for &b in data {
        c ^= b as u32;
        for _ in 0..8 {
            c = if c & 1 != 0 { 0xedb8_8320 ^ (c >> 1) } else { c >> 1 };
        }
    }
    !c
}

/// An uncompressed (stored) PNG, enough for a preview.
fn png(w: u32, h: u32, rgba: &[u8]) -> Vec<u8> {
    let mut raw = Vec::new();
    for y in 0..h as usize {
        raw.push(0);
        raw.extend_from_slice(&rgba[y * w as usize * 4..(y + 1) * w as usize * 4]);
    }
    let mut z = vec![0x78, 0x01];
    for (i, chunk) in raw.chunks(65535).enumerate() {
        let last = (i + 1) * 65535 >= raw.len();
        z.push(last as u8);
        let n = chunk.len() as u16;
        z.extend_from_slice(&n.to_le_bytes());
        z.extend_from_slice(&(!n).to_le_bytes());
        z.extend_from_slice(chunk);
    }
    let (mut a, mut b) = (1u32, 0u32);
    for &v in &raw {
        a = (a + v as u32) % 65521;
        b = (b + a) % 65521;
    }
    z.extend_from_slice(&((b << 16) | a).to_be_bytes());
    let mut out = vec![0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a];
    let mut chunk = |t: &[u8], d: &[u8]| {
        out.extend_from_slice(&(d.len() as u32).to_be_bytes());
        let mut td = t.to_vec();
        td.extend_from_slice(d);
        out.extend_from_slice(&td);
        out.extend_from_slice(&crc32(&td).to_be_bytes());
    };
    let mut ihdr = Vec::new();
    ihdr.extend_from_slice(&w.to_be_bytes());
    ihdr.extend_from_slice(&h.to_be_bytes());
    ihdr.extend_from_slice(&[8, 6, 0, 0, 0]);
    chunk(b"IHDR", &ihdr);
    chunk(b"IDAT", &z);
    chunk(b"IEND", &[]);
    out
}

fn b64(data: &[u8]) -> String {
    const T: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut s = String::new();
    for c in data.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        for k in 0..4 {
            if k <= c.len() {
                s.push(T[(n >> (18 - 6 * k) & 63) as usize] as char);
            } else {
                s.push('=');
            }
        }
    }
    s
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let out = args.first().cloned().unwrap_or_else(|| "face.svg".into());
    let named = |n: &String| PRESETS.iter().find(|(name, _)| name.eq_ignore_ascii_case(n)).map(|(_, s)| *s);
    let settings = args.get(1).and_then(named).unwrap_or(PRESETS[2].1);
    let list = Descant::params();
    let mut values: Vec<f32> = list.iter().map(|p| p.default).collect();
    for (id, v) in values_for(&settings) {
        values[id as usize] = v;
    }
    let shown = Arc::new(Shown::default());
    let mut face = Face::new(shown.clone());
    let text_fn = |id: u32, v: f32| Descant::param_text(id, v);
    let mut edits = Vec::new();
    let mut canvas = Canvas::new();
    // A few frames so that the roll fills.
    let mut raw: af2_plugin::abi::EditorInput = unsafe { std::mem::zeroed() };
    for f in 0..105 {
        // A few chords in C, with this preset's harmony.
        let bar = [[48, 60, 64, 67], [45, 60, 64, 69], [53, 60, 65, 69], [43, 59, 62, 67]];
        let chord = bar[(f / 22) % 4];
        let mut heard = Heard::default();
        if f % 22 < 19 {
            heard.input = chord.iter().fold(0, |m, n| m | 1 << n);
            let sung = if settings.melody { &chord[3..] } else { &chord[1..] };
            for (v, x) in settings.voices.iter().enumerate().filter(|(_, x)| x.on) {
                sung.iter().for_each(|n| heard.voices[v] |= 1 << (n + settings.scale.shift(settings.key, *n, x.steps)));
            }
        }
        shown.store(heard, Some(0));
        raw.time = 1.0 + f as f64 * 0.05;
        let input = Input::from_struct(raw);
        canvas.clear();
        let mut params = Params::new(&list, &mut values, &text_fn, &mut edits, false);
        face.draw(&mut canvas, &input, &mut params);
        if f == 0 {
            // keep the first frame's image uploads
            let first: Vec<u8> = canvas.bytes().to_vec();
            std::fs::write("/tmp/face_first.bin", &first).ok();
        }
    }
    canvas.finish();
    let (w, h) = face.size();
    let first = std::fs::read("/tmp/face_first.bin").unwrap_or_default();

    let mut images = std::collections::HashMap::new();
    for cmd in commands(&first) {
        if let Command::ImageUpload { id, width, height, rgba } = cmd {
            images.insert(id, (width, height, rgba.to_vec()));
        }
    }
    let mut defs = String::new();
    let mut body = String::new();
    let mut n = 0;
    let mut open_clips = 0;
    let mut tinted: std::collections::HashMap<(u32, [u8; 4]), String> = std::collections::HashMap::new();
    for cmd in commands(canvas.bytes()) {
        n += 1;
        match cmd {
            Command::RectFill { rect, rounding, color } => {
                let _ = write!(body, "<rect x='{}' y='{}' width='{}' height='{}' rx='{}' fill='{}'/>", rect.left(), rect.top(), rect.width(), rect.height(), rounding.nw, col(color));
            }
            Command::RectStroke { rect, rounding, stroke } => {
                let _ = write!(body, "<rect x='{}' y='{}' width='{}' height='{}' rx='{}' fill='none' stroke='{}' stroke-width='{}'/>", rect.left(), rect.top(), rect.width(), rect.height(), rounding.nw, col(stroke.color), stroke.width);
            }
            Command::Gradient { rect, horizontal, stops } => {
                let (x2, y2) = if horizontal { (1, 0) } else { (0, 1) };
                let _ = write!(defs, "<linearGradient id='g{n}' x1='0' y1='0' x2='{x2}' y2='{y2}'>");
                for (t, c) in stops.iter() {
                    let _ = write!(defs, "<stop offset='{t}' stop-color='{}'/>", col(c));
                }
                defs.push_str("</linearGradient>");
                let _ = write!(body, "<rect x='{}' y='{}' width='{}' height='{}' fill='url(#g{n})'/>", rect.left(), rect.top(), rect.width(), rect.height());
            }
            Command::Line { stroke, closed, points } => {
                let pts: Vec<String> = points.iter().map(|p| format!("{},{}", p.x, p.y)).collect();
                let tag = if closed { "polygon" } else { "polyline" };
                let _ = write!(body, "<{tag} points='{}' fill='none' stroke='{}' stroke-width='{}' stroke-linecap='round'/>", pts.join(" "), col(stroke.color), stroke.width);
            }
            Command::CircleFill { center, radius, color } => {
                let _ = write!(body, "<circle cx='{}' cy='{}' r='{}' fill='{}'/>", center.x, center.y, radius, col(color));
            }
            Command::CircleStroke { center, radius, stroke } => {
                let _ = write!(body, "<circle cx='{}' cy='{}' r='{}' fill='none' stroke='{}' stroke-width='{}'/>", center.x, center.y, radius, col(stroke.color), stroke.width);
            }
            Command::Arc { center, radius, from, to, stroke } => {
                let p0 = center + Vec2::angled(from) * radius;
                let p1 = center + Vec2::angled(to) * radius;
                let large = ((to - from).abs() > std::f32::consts::PI) as u8;
                let sweep = (to > from) as u8;
                let _ = write!(body, "<path d='M{} {} A{} {} 0 {} {} {} {}' fill='none' stroke='{}' stroke-width='{}'/>", p0.x, p0.y, radius, radius, large, sweep, p1.x, p1.y, col(stroke.color), stroke.width);
            }
            Command::Convex { fill, stroke, points } => {
                let pts: Vec<String> = points.iter().map(|p| format!("{},{}", p.x, p.y)).collect();
                let _ = write!(body, "<polygon points='{}' fill='{}' stroke='{}' stroke-width='{}'/>", pts.join(" "), col(fill), col(stroke.color), stroke.width);
            }
            Command::Text { pos, size, color, align, family, text } => {
                let anchor = ["start", "middle", "end"][align.0[0].min(2) as usize];
                let base = ["hanging", "central", "text-after-edge"][align.0[1].min(2) as usize];
                let fam = if family == FontFamily::Monospace { "DejaVu Sans Mono, monospace" } else { "DejaVu Sans, Arial, sans-serif" };
                let t = text.replace('&', "&amp;").replace('<', "&lt;").replace('\'', "&#39;");
                let _ = write!(body, "<text x='{}' y='{}' font-size='{}' font-family='{fam}' text-anchor='{anchor}' dominant-baseline='{base}' fill='{}'>{t}</text>", pos.x, pos.y, size, col(color));
            }
            Command::Image { id, rect, uv, tint } => {
                let Some((iw, ih, rgba)) = images.get(&id) else { continue };
                let key = (id, tint.0);
                let pid = tinted.len();
                let pat = tinted.entry(key).or_insert_with(|| {
                    let (tr, tg, tb, ta) = unmul(tint);
                    let px: Vec<u8> = rgba
                        .chunks(4)
                        .flat_map(|p| {
                            [
                                (p[0] as u32 * tr as u32 / 255) as u8,
                                (p[1] as u32 * tg as u32 / 255) as u8,
                                (p[2] as u32 * tb as u32 / 255) as u8,
                                (p[3] as f32 * ta) as u8,
                            ]
                        })
                        .collect();
                    format!("data:image/png;base64,{}", b64(&png(*iw, *ih, &px)))
                });
                let tw = rect.width() / uv.width().max(1e-6);
                let th = rect.height() / uv.height().max(1e-6);
                let _ = write!(defs, "<pattern id='p{n}' patternUnits='userSpaceOnUse' x='{}' y='{}' width='{tw}' height='{th}'><image href='{pat}' width='{tw}' height='{th}' preserveAspectRatio='none'/></pattern>", rect.left() - uv.left() * tw, rect.top() - uv.top() * th);
                let _ = pid;
                let _ = write!(body, "<rect x='{}' y='{}' width='{}' height='{}' fill='url(#p{n})'/>", rect.left(), rect.top(), rect.width(), rect.height());
            }
            Command::ClipPush { rect } => {
                let _ = write!(defs, "<clipPath id='c{n}'><rect x='{}' y='{}' width='{}' height='{}'/></clipPath>", rect.left(), rect.top(), rect.width(), rect.height());
                let _ = write!(body, "<g clip-path='url(#c{n})'>");
                open_clips += 1;
            }
            Command::ClipPop
                if open_clips > 0 => {
                    body.push_str("</g>");
                    open_clips -= 1;
                }
            _ => {}
        }
    }
    for _ in 0..open_clips {
        body.push_str("</g>");
    }
    let svg = format!(
        "<svg xmlns='http://www.w3.org/2000/svg' width='{}' height='{}' viewBox='0 0 {w} {h}'><defs>{defs}</defs>{body}</svg>",
        w * 2.0,
        h * 2.0
    );
    std::fs::write(&out, svg).unwrap();
    println!("wrote {out} ({n} commands, {} edits)", edits.len());
}
