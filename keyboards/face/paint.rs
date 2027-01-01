//! The painted parts. Compiled into both wrappers, like `layout.rs`.

use crate::gfx::*;
use crate::layout::*;
use keys_dsp::{Kind, Spec};

pub fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let f = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t) as u8;
    Color32::from_rgb(f(a.r(), b.r()), f(a.g(), b.g()), f(a.b(), b.b()))
}

pub fn wood(c: &Canvas, r: Rect, base: Color32) {
    c.gradient(r, mix(base, Color32::WHITE, 0.08), mix(base, Color32::BLACK, 0.25));
    for i in 0..13 {
        let f = (i as f32 * 0.618).fract();
        let x = r.left() + (i as f32 + 0.5) / 13.0 * r.width();
        let col = if i % 3 == 0 { mix(base, Color32::WHITE, 0.16) } else { mix(base, Color32::BLACK, 0.4) };
        let points: Vec<Pos2> = (0..=16)
            .map(|s| {
                let y = r.top() + r.height() * s as f32 / 16.0;
                let wave = ((s as f32 * 0.55 + f * 6.0).sin() + 0.5 * (s as f32 * 1.3 + f * 9.0).sin()) * 0.9;
                Pos2::new((x + wave).clamp(r.left(), r.right()), y)
            })
            .collect();
        c.path(&points, 0.4 + 0.7 * f, col.gamma_multiply(0.5));
    }
    c.line(Pos2::new(r.left() + 0.5, r.top()), Pos2::new(r.left() + 0.5, r.bottom()), 1.0, Color32::from_black_alpha(120));
    c.line(Pos2::new(r.right() - 0.5, r.top()), Pos2::new(r.right() - 0.5, r.bottom()), 1.0, Color32::from_black_alpha(120));
}

const SWEEP: f32 = 2.45;

fn around(at: Pos2, r: f32, angle: f32) -> Pos2 {
    at + Vec2::new(angle.sin(), -angle.cos()) * r
}

/// Names read "Filter: Attack" in the host; the panel's group says the first part.
pub fn short(name: &str) -> &str {
    name.rsplit(": ").next().unwrap_or(name)
}

pub fn steps_of(spec: &Spec) -> f32 {
    match spec.kind {
        Kind::Choice(names) => names.len() as f32 - 1.0,
        Kind::Drawbar => 8.0,
        _ => 0.0,
    }
}

/// Where a click on a rotary switch turns it: to the nearest written position,
/// or one step on from the middle.
pub fn rotary_pick(cell: Rect, look: Look, steps: f32, value: f32, p: Pos2) -> f32 {
    let d = p - dial_center(cell, look);
    let a = d.x.atan2(-d.y);
    if d.length() > 12.0 {
        ((a / spread(steps) + 1.0) * 0.5 * steps).round().clamp(0.0, steps) / steps
    } else if value >= 1.0 {
        0.0
    } else {
        value + 1.0 / steps
    }
}

fn shrink(r: Rect, x: f32, y: f32) -> Rect {
    Rect::from_min_max(r.min + Vec2::new(x, y), r.max - Vec2::new(x, y))
}

pub fn paint_group(c: &Canvas, t: &Theme, g: &Group, area: Rect) {
    match t.inset {
        Some(fill) => c.rect(area, 5.0, fill, Stroke::new(1.0, Color32::from_black_alpha(90))),
        None => c.rect(area, 3.0, Color32::TRANSPARENT, Stroke::new(1.0, t.dim.gamma_multiply(0.45))),
    }
    c.label(Pos2::new(area.center().x, area.top() + 12.0), Align2::CENTER_CENTER, g.title, 12.5, area.width() - 8.0, t.accent);
}

pub fn paint_keys(c: &Canvas, t: &Theme, keys: &[(u8, Rect)], area: Rect, lit: u128) {
    c.rect(area.expand(2.0), 2.0, rgb(0x0b0a09), Stroke::NONE);
    for pass in [false, true] {
        for (n, r) in keys.iter().filter(|(n, _)| is_black(*n) == pass) {
            let on = lit >> n & 1 == 1;
            let (top, low) = match (pass, on) {
                (false, false) => (rgb(0xe9e2d2), rgb(0xf6f1e6)),
                (true, false) => (rgb(0x2e2b29), rgb(0x141211)),
                (false, true) => (t.accent, mix(t.accent, Color32::WHITE, 0.35)),
                (true, true) => (t.accent, mix(t.accent, Color32::BLACK, 0.3)),
            };
            let r = if pass { *r } else { shrink(*r, 0.6, 0.0) };
            c.gradient(r, top, low);
            if pass {
                c.gradient(Rect::from_min_max(Pos2::new(r.left() + 1.5, r.bottom() - 6.0), r.max - Vec2::new(1.5, 1.5)), mix(top, Color32::WHITE, 0.18), low);
            } else if n % 12 == 0 {
                c.text(Pos2::new(r.center().x, r.bottom() - 8.0), Align2::CENTER_CENTER, &format!("C{}", n / 12 - 1), 9.0, rgb(0x8d8472));
            }
        }
    }
}

pub fn paint_presets(c: &Canvas, t: &Theme, w: f32, name: &str, hot: [bool; 2]) {
    let (all, arrows) = preset_box(w);
    c.rect(all, 4.0, t.face_low, Stroke::new(1.0, t.dim.gamma_multiply(0.6)));
    c.label(all.center(), Align2::CENTER_CENTER, name, 14.5, 172.0, t.ink);
    for side in 0..2 {
        let (p, d) = (arrows[side].center(), if side == 0 { -4.0 } else { 4.0 });
        let col = if hot[side] { t.accent } else { t.dim };
        c.poly(&[p + Vec2::new(d, 0.0), p + Vec2::new(-d * 0.6, -5.0), p + Vec2::new(-d * 0.6, 5.0)], col);
    }
}

/// `value` runs 0 to 1 along the control's travel; `label` is what to write under it.
#[allow(clippy::too_many_arguments)]
pub fn paint_control(c: &Canvas, t: &Theme, spec: &Spec, look: Look, cell: Rect, value: f32, label: &str, hot: bool) {
    let name = short(spec.name);
    let steps = steps_of(spec);
    let ink = if hot { t.accent } else { t.ink };
    match look {
        Look::Knob | Look::Big | Look::Rotary => {
            let r = match look {
                Look::Big => 25.0f32,
                Look::Rotary => 17.0,
                _ => 18.0,
            }
            .min(cell.height() * 0.3);
            let at = dial_center(cell, look);
            let angle = if let (Look::Rotary, Kind::Choice(names)) = (look, spec.kind) {
                let sp = spread(steps);
                for (i, n) in names.iter().enumerate() {
                    let a = (i as f32 / steps * 2.0 - 1.0) * sp;
                    let on = (value * steps).round() as usize == i;
                    let col = if on { t.accent } else { t.dim };
                    c.line(around(at, r + 3.0, a), around(at, r + 6.0, a), 1.2, col);
                    let align = if a.sin() < -0.25 { Align2::RIGHT_CENTER } else if a.sin() > 0.25 { Align2::LEFT_CENTER } else { Align2::CENTER_BOTTOM };
                    c.text(around(at, r + 8.5, a), align, n, 10.5, col);
                }
                (value * 2.0 - 1.0) * sp
            } else {
                for i in 0..=10 {
                    let a = (i as f32 / 5.0 - 1.0) * SWEEP;
                    let long = if i % 5 == 0 { 5.5 } else { 3.5 };
                    c.line(around(at, r + 3.0, a), around(at, r + 3.0 + long, a), 1.1, t.dim);
                }
                (value * 2.0 - 1.0) * SWEEP
            };
            c.circle(at + Vec2::new(1.5, 3.0), r + 1.5, Color32::from_black_alpha(90));
            c.circle(at, r + 0.5, mix(t.knob, Color32::BLACK, 0.45));
            c.circle(at, r - 0.5, t.knob);
            for i in 0..24 {
                let a = i as f32 / 24.0 * std::f32::consts::TAU + angle;
                c.line(around(at, r - 2.5, a), around(at, r - 0.3, a), 0.8, mix(t.knob, Color32::BLACK, 0.4));
            }
            c.circle(at, r * 0.68, mix(t.cap, Color32::BLACK, 0.3));
            c.circle(at + Vec2::new(-0.4, -0.7), r * 0.63, t.cap);
            c.circle(at + Vec2::new(-r * 0.14, -r * 0.2), r * 0.38, mix(t.cap, Color32::WHITE, 0.16));
            c.line(around(at, r * 0.3, angle), around(at, r - 0.8, angle), 2.3, t.pointer);
            let y = if matches!(look, Look::Rotary) { cell.bottom() - 11.0 } else { at.y + r + 16.0 };
            c.label(Pos2::new(at.x, y), Align2::CENTER_CENTER, label, 12.0, cell.width() - 2.0, ink);
        }
        Look::Bar(cap) => {
            let (x, top) = (cell.center().x, cell.top() + 20.0);
            let travel = bar_travel(cell);
            c.label(Pos2::new(x, cell.top() + 8.0), Align2::CENTER_CENTER, name, 11.5, cell.width() - 2.0, ink);
            let well = Rect::from_min_max(Pos2::new(x - 7.0, top), Pos2::new(x + 7.0, cell.bottom() - 6.0));
            c.rect(well, 2.0, Color32::from_rgb(12, 10, 9), Stroke::NONE);
            let y = top + 6.0 + travel * value;
            let stem = Rect::from_min_max(Pos2::new(x - 5.0, top), Pos2::new(x + 5.0, y));
            c.gradient(stem, Color32::from_rgb(222, 214, 196), Color32::from_rgb(196, 186, 165));
            for n in 1..=8 {
                let ny = y - (n as f32 - 0.5) * travel / 8.0;
                if ny > top + 4.0 {
                    c.text(Pos2::new(x, ny), Align2::CENTER_CENTER, &n_text(9 - n, value), 8.5, Color32::from_rgb(70, 52, 38));
                }
            }
            let head = Rect::from_min_max(Pos2::new(x - 12.0, y), Pos2::new(x + 12.0, y + 24.0));
            c.rect(head.translate(Vec2::new(1.5, 3.0)), 4.0, Color32::from_black_alpha(110), Stroke::NONE);
            c.rect(head, 4.0, mix(cap, Color32::BLACK, 0.25), Stroke::NONE);
            c.rect(shrink(head, 2.0, 2.5), 3.0, if hot { mix(cap, Color32::WHITE, 0.2) } else { cap }, Stroke::NONE);
            c.rect(Rect::from_min_size(head.min + Vec2::new(4.0, 5.0), Vec2::new(16.0, 3.0)), 1.0, mix(cap, Color32::WHITE, 0.35), Stroke::NONE);
        }
        Look::Tab(color) | Look::Rocker(color) => {
            let on = value > 0.5;
            let tab = matches!(look, Look::Tab(_));
            let size = if tab { Vec2::new((cell.width() - 8.0).min(66.0), (cell.height() - 8.0).min(62.0)) } else { Vec2::new(26.0, (cell.height() - 24.0).min(46.0)) };
            let at = if tab { cell.center() } else { cell.center() - Vec2::new(0.0, 8.0) };
            let r = Rect::from_center_size(at, size);
            c.rect(r.expand(2.0), 4.0, Color32::from_rgb(10, 9, 8), Stroke::NONE);
            // Pressed in at the bottom when on, at the top when off.
            let (light, dark) = (mix(color, Color32::WHITE, 0.16), mix(color, Color32::BLACK, 0.38));
            let split = if on { r.top() + r.height() * 0.58 } else { r.top() + r.height() * 0.42 };
            let (up, low) = (Rect::from_min_max(r.min, Pos2::new(r.right(), split)), Rect::from_min_max(Pos2::new(r.left(), split), r.max));
            c.gradient(up, if on { light } else { dark }, if on { color } else { mix(dark, color, 0.4) });
            c.gradient(low, if on { mix(dark, color, 0.4) } else { color }, if on { dark } else { light });
            let lamp = Pos2::new(r.center().x, r.top() + 8.0);
            if on {
                c.circle(lamp, 5.0, t.accent.gamma_multiply(0.35));
            }
            c.circle(lamp, 2.8, if on { mix(t.accent, Color32::WHITE, 0.3) } else { Color32::from_rgb(40, 30, 26) });
            if tab {
                let dark_text = color.r() as u32 + color.g() as u32 + color.b() as u32 > 380;
                let col = if dark_text { Color32::from_rgb(28, 22, 18) } else { Color32::from_rgb(245, 238, 224) };
                c.label(Pos2::new(r.center().x, r.bottom() - 15.0), Align2::CENTER_CENTER, name, 11.5, r.width() - 6.0, col);
            } else {
                c.label(Pos2::new(at.x, r.bottom() + 12.0), Align2::CENTER_CENTER, name, 11.5, cell.width() - 2.0, ink);
            }
        }
    }
}

/// The number that shows `n` places up the stem of a drawbar.
fn n_text(n: i32, value: f32) -> String {
    let shown = (value * 8.0).round() as i32 - 8 + n;
    if shown > 0 { shown.to_string() } else { String::new() }
}

pub fn bar_travel(cell: Rect) -> f32 {
    (cell.height() - 62.0).max(40.0)
}

pub fn spread(steps: f32) -> f32 {
    (0.52 * steps).min(2.1)
}

pub fn dial_center(cell: Rect, look: Look) -> Pos2 {
    let up = match look {
        Look::Rotary => 4.0,
        Look::Big => 9.0,
        _ => 8.0,
    };
    cell.center() - Vec2::new(0.0, up)
}
