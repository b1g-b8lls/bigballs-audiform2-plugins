//! Cutroom's own panel: a 1960s disc-transfer console.
//!
//! Walnut cheeks, a black meter bridge with two backlit VU meters (gain
//! reduction and output), a two-way chain selector with pilot lamps and a
//! cutter HF-limit lamp row, and below it six enamel modules (Tape,
//! Program EQ, Limiter, Space, Cut, Output) with bakelite knobs,
//! chicken-head selectors and chrome bat switches.
//!
//! Every texture is drawn in code at start-up (no image files). The meters
//! read atomics the audio side writes; parameters move only through
//! [`Params`], so the host records automation and undo as usual.

use std::f32::consts::PI;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;

use af2_plugin::editor::*;

use crate::id::*;

pub const W: f32 = 1175.0;
pub const H: f32 = 470.0;

/// What the audio side shows the panel. Levels are linear, as f32 bits.
#[derive(Default)]
pub struct Meters {
    /// Limiter gain reduction, dB (latest).
    pub gr: AtomicU32,
    /// Cutter HF limiter reduction, dB (latest).
    pub hf: AtomicU32,
    /// Output peak since the panel last looked.
    pub out: AtomicU32,
}

impl Meters {
    pub fn store(&self, gr: f32, hf: f32, peak: f32) {
        self.gr.store(gr.max(0.0).to_bits(), Ordering::Relaxed);
        self.hf.store(hf.max(0.0).to_bits(), Ordering::Relaxed);
        if peak.is_finite() {
            self.out.fetch_max(peak.max(0.0).to_bits(), Ordering::Relaxed);
        }
    }
}

// ------------------------------------------------------------ palette

const INK: Color32 = Color32::from_rgb(238, 234, 222);
const INK_DIM: Color32 = Color32::from_rgb(178, 182, 182);
const ENAMEL_TOP: Color32 = Color32::from_rgb(92, 108, 116);
const ENAMEL_BOTTOM: Color32 = Color32::from_rgb(70, 84, 92);
const BRIDGE: Color32 = Color32::from_rgb(22, 22, 24);
const ALU: Color32 = Color32::from_rgb(206, 208, 210);
const AMBER: Color32 = Color32::from_rgb(255, 170, 60);
const RED_LAMP: Color32 = Color32::from_rgb(255, 64, 40);
const GREEN_LAMP: Color32 = Color32::from_rgb(110, 230, 110);
const METER_FACE: Color32 = Color32::from_rgb(244, 226, 178);
const METER_INK: Color32 = Color32::from_rgb(40, 32, 24);
const METER_RED: Color32 = Color32::from_rgb(196, 36, 30);

const IMG_BRUSHED: u32 = 1;
const IMG_WOOD: u32 = 2;
const IMG_ENAMEL: u32 = 3;

fn shade(c: Color32, k: f32) -> Color32 {
    let f = |v: u8| (v as f32 * k).clamp(0.0, 255.0) as u8;
    Color32::from_rgb(f(c.r()), f(c.g()), f(c.b()))
}

// ------------------------------------------------------------ textures

/// A small deterministic hash noise, 0..1.
fn hash(x: u32, y: u32, seed: u32) -> f32 {
    let mut h = x.wrapping_mul(374_761_393) ^ y.wrapping_mul(668_265_263) ^ seed.wrapping_mul(2_246_822_519);
    h = (h ^ (h >> 13)).wrapping_mul(1_274_126_177);
    h ^= h >> 16;
    (h & 0xffff) as f32 / 65535.0
}

fn smooth_noise(x: f32, y: f32, seed: u32) -> f32 {
    let (xi, yi) = (x.floor(), y.floor());
    let (fx, fy) = (x - xi, y - yi);
    let (sx, sy) = (fx * fx * (3.0 - 2.0 * fx), fy * fy * (3.0 - 2.0 * fy));
    let (x0, y0) = (xi as i32 as u32, yi as i32 as u32);
    let a = hash(x0, y0, seed);
    let b = hash(x0.wrapping_add(1), y0, seed);
    let c = hash(x0, y0.wrapping_add(1), seed);
    let d = hash(x0.wrapping_add(1), y0.wrapping_add(1), seed);
    let top = a + (b - a) * sx;
    let bot = c + (d - c) * sx;
    top + (bot - top) * sy
}

/// Brushed aluminium: long horizontal streaks.
fn brushed(w: u32, h: u32) -> Vec<u8> {
    let mut v = Vec::with_capacity((w * h * 4) as usize);
    for y in 0..h {
        let row = hash(0, y, 7) * 0.5 + smooth_noise(0.0, y as f32 / 3.0, 9) * 0.5;
        for x in 0..w {
            let streak = smooth_noise(x as f32 / 60.0, y as f32 * 1.7, 11);
            let grain = hash(x, y, 13);
            let l = 196.0 + 26.0 * (row - 0.5) + 14.0 * (streak - 0.5) + 6.0 * (grain - 0.5);
            let l = l.clamp(0.0, 255.0) as u8;
            v.extend_from_slice(&[l, l, l.saturating_add(3), 255]);
        }
    }
    v
}

/// Walnut: dark brown with flowing grain lines.
fn walnut(w: u32, h: u32) -> Vec<u8> {
    let mut v = Vec::with_capacity((w * h * 4) as usize);
    for y in 0..h {
        for x in 0..w {
            let warp = smooth_noise(x as f32 / 18.0, y as f32 / 90.0, 3) * 6.0;
            let ring = ((x as f32 * 0.55 + warp * 3.0 + smooth_noise(0.0, y as f32 / 40.0, 5) * 4.0).sin() * 0.5 + 0.5).powf(3.0);
            let fleck = hash(x, y, 17);
            let k = 0.78 + 0.22 * smooth_noise(x as f32 / 6.0, y as f32 / 140.0, 19) - 0.25 * ring + 0.05 * (fleck - 0.5);
            let (r, g, b) = (92.0 * k, 58.0 * k, 34.0 * k);
            v.extend_from_slice(&[r as u8, g as u8, b as u8, 255]);
        }
    }
    v
}

/// Hammertone enamel: soft mottling, used as a tinted overlay.
fn enamel(w: u32, h: u32) -> Vec<u8> {
    let mut v = Vec::with_capacity((w * h * 4) as usize);
    for y in 0..h {
        for x in 0..w {
            let m = smooth_noise(x as f32 / 5.0, y as f32 / 5.0, 23) * 0.6 + smooth_noise(x as f32 / 1.6, y as f32 / 1.6, 29) * 0.4;
            let a = (m * 70.0) as u8;
            v.extend_from_slice(&[255, 255, 255, a]);
        }
    }
    v
}

// ------------------------------------------------------------ the face

pub struct Face {
    meters: Arc<Meters>,
    textures: Option<(Vec<u8>, Vec<u8>, Vec<u8>)>,
    /// The stepped control being dragged and its travel so far (0..1).
    drag: Option<(u32, f32)>,
    out_vu: f32,
    gr_vu: f32,
    hf_lamp: f32,
    last_time: f64,
}

impl Face {
    pub fn new(meters: Arc<Meters>) -> Face {
        Face { meters, textures: None, drag: None, out_vu: 0.0, gr_vu: 0.0, hf_lamp: 0.0, last_time: 0.0 }
    }
}

fn screw(c: &mut Canvas, p: Pos2) {
    c.circle_filled(p + vec2(0.0, 0.8), 4.6, Color32::from_black_alpha(120));
    c.circle_filled(p, 4.2, Color32::from_rgb(150, 152, 154));
    c.circle_filled(p - vec2(0.8, 0.8), 3.0, Color32::from_rgb(196, 198, 200));
    c.line_segment([p + vec2(-2.8, 1.0), p + vec2(2.8, -1.0)], Stroke::new(1.1, Color32::from_rgb(70, 72, 74)));
}

/// Screen-printed lettering: white paint with a faint shadow.
fn label(c: &mut Canvas, p: Pos2, align: Align2, text: &str, size: f32, color: Color32) {
    c.text(p + vec2(0.0, 0.7), align, text, FontId::proportional(size), Color32::from_black_alpha(110));
    c.text(p, align, text, FontId::proportional(size), color);
}

fn lamp(c: &mut Canvas, p: Pos2, r: f32, color: Color32, on: f32) {
    c.circle_filled(p, r + 2.2, Color32::from_rgb(150, 150, 152));
    c.circle_filled(p, r + 1.2, Color32::from_rgb(40, 40, 42));
    let on = on.clamp(0.0, 1.0);
    if on > 0.02 {
        c.circle_filled(p, r * 2.6, color.gamma_multiply(0.18 * on));
    }
    c.circle_filled(p, r, shade(color, 0.28 + 0.72 * on));
    c.circle_filled(p - vec2(r * 0.3, r * 0.35), r * 0.38, Color32::from_white_alpha((60.0 + 150.0 * on) as u8));
}

/// Tick marks and an optional row of numbers around a knob.
fn scale_ticks(c: &mut Canvas, center: Pos2, r: f32, n: usize, color: Color32) {
    for k in 0..n {
        let a = START + SWEEP * k as f32 / (n - 1).max(1) as f32;
        let d = Vec2::angled(a);
        let long = k == 0 || k == n - 1 || (n % 2 == 1 && k == n / 2);
        let (r0, r1) = if long { (r + 3.5, r + 8.0) } else { (r + 4.0, r + 6.5) };
        c.line_segment([center + d * r0, center + d * r1], Stroke::new(0.9, color));
    }
}

const START: f32 = PI * 0.75;
const SWEEP: f32 = PI * 1.5;

/// A black bakelite knob with a polished skirt and a white pointer line.
fn bakelite(c: &mut Canvas, center: Pos2, r: f32, n: f32) {
    // Shadow and skirt.
    c.circle_filled(center + vec2(0.0, 2.2), r + 2.0, Color32::from_black_alpha(130));
    c.circle_filled(center, r + 1.2, Color32::from_rgb(170, 172, 174));
    c.circle_filled(center + vec2(0.0, 0.6), r, Color32::from_rgb(110, 112, 114));
    for k in 0..24 {
        // Knurled edge.
        let a = k as f32 / 24.0 * PI * 2.0;
        let d = Vec2::angled(a);
        c.line_segment([center + d * (r - 0.6), center + d * (r + 1.0)], Stroke::new(0.7, Color32::from_rgb(60, 60, 62)));
    }
    let cap = r * 0.8;
    c.circle_filled(center, cap, Color32::from_rgb(18, 17, 16));
    c.circle_filled(center - vec2(cap * 0.2, cap * 0.28), cap * 0.75, Color32::from_rgb(30, 28, 27));
    c.circle_filled(center - vec2(cap * 0.34, cap * 0.42), cap * 0.3, Color32::from_rgb(58, 55, 52));
    let d = Vec2::angled(START + SWEEP * n);
    c.line_segment([center + d * (cap * 0.25), center + d * (r + 0.8)], Stroke::new(2.0, Color32::from_rgb(240, 236, 226)));
}

/// A chicken-head pointer knob for stepped selectors.
fn chicken_head(c: &mut Canvas, center: Pos2, r: f32, angle: f32) {
    let d = Vec2::angled(angle);
    let side = vec2(-d.y, d.x);
    c.circle_filled(center + vec2(0.0, 2.0), r * 0.62, Color32::from_black_alpha(130));
    let tip = center + d * (r + 3.0);
    let tail = center - d * (r * 0.72);
    let body = [tip + vec2(0.0, 2.0), center + side * (r * 0.42) + vec2(0.0, 2.0), tail + vec2(0.0, 2.0), center - side * (r * 0.42) + vec2(0.0, 2.0)];
    c.convex_polygon(&body, Color32::from_black_alpha(110), Stroke::new(0.0, Color32::TRANSPARENT));
    let body = [tip, center + side * (r * 0.42), tail, center - side * (r * 0.42)];
    c.convex_polygon(&body, Color32::from_rgb(20, 19, 18), Stroke::new(0.8, Color32::from_rgb(70, 68, 66)));
    c.circle_filled(center, r * 0.55, Color32::from_rgb(26, 25, 24));
    c.circle_filled(center - vec2(r * 0.15, r * 0.2), r * 0.34, Color32::from_rgb(52, 50, 48));
    c.line_segment([center + d * (r * 0.5), tip - d * 1.5], Stroke::new(1.6, Color32::from_rgb(236, 232, 220)));
}

impl Face {
    /// A continuous knob: drag, Shift for fine, double-click resets.
    #[allow(clippy::too_many_arguments)]
    fn knob(&mut self, c: &mut Canvas, input: &Input, params: &mut Params<'_>, id: u32, center: Pos2, r: f32, name: &str) {
        let hit = Rect::from_center_size(center, vec2(r * 2.6, r * 2.6));
        let active = controls::knob(input, params, id, hit, 0.005);
        let hover = input.hovered(hit);
        scale_ticks(c, center, r, 11, INK_DIM);
        bakelite(c, center, r, params.normalized(id));
        label(c, center - vec2(0.0, r + 13.0), Align2::CENTER_CENTER, name, 8.0, INK);
        let value = params.text(id);
        let vc = if active || hover { Color32::WHITE } else { INK_DIM };
        c.text(center + vec2(0.0, r + 13.0), Align2::CENTER_CENTER, &value, FontId::monospace(7.0), vc);
        if active {
            c.cursor(Cursor::Grabbing);
        } else if hover {
            c.cursor(Cursor::Grab);
            c.tooltip(format!("{name}: {value}"));
        }
    }

    /// A stepped selector: drag or wheel through the positions, or click
    /// a position's label.
    #[allow(clippy::too_many_arguments)]
    fn selector(
        &mut self,
        c: &mut Canvas,
        input: &Input,
        params: &mut Params<'_>,
        id: u32,
        center: Pos2,
        r: f32,
        name: &str,
        marks: &[&str],
    ) {
        let Some(p) = params.param(id).cloned() else { return };
        let n = marks.len().max(2);
        let hit = Rect::from_center_size(center, vec2(r * 2.4, r * 2.4));
        let hover = input.hovered(hit);
        // Drag with our own running travel, so small moves add up.
        if input.double_clicked_in(hit) {
            params.reset(id);
        } else {
            if input.pressed_in(hit) {
                params.begin_edit(id);
                self.drag = Some((id, params.normalized(id)));
            }
            if let Some((d_id, acc)) = self.drag {
                if d_id == id && input.held(hit) && input.drag_delta != Vec2::ZERO {
                    let fine = if input.fine() { 0.3 } else { 1.0 };
                    let acc = (acc + (input.drag_delta.x - input.drag_delta.y) * 0.008 * fine).clamp(0.0, 1.0);
                    self.drag = Some((id, acc));
                    params.set_normalized(id, acc);
                }
            }
            if input.released_from(hit) {
                params.end_edit(id);
                self.drag = None;
            }
            if !input.down && input.wheel.y != 0.0 && hover {
                let to = (params.get(id) + input.wheel.y.signum()).clamp(p.min, p.max);
                params.begin_edit(id);
                params.set(id, to);
                params.end_edit(id);
            }
        }
        // Positions spread over a narrower arc than a knob's sweep.
        let span = PI * (0.45 + 0.13 * n as f32).min(1.5);
        let a0 = -PI / 2.0 - span / 2.0;
        let pos_angle = |k: usize| a0 + span * k as f32 / (n - 1) as f32;
        let cur = ((params.get(id) - p.min).round().max(0.0) as usize).min(n - 1);
        for (k, m) in marks.iter().enumerate() {
            let a = pos_angle(k);
            let d = Vec2::angled(a);
            c.line_segment([center + d * (r + 3.0), center + d * (r + 6.0)], Stroke::new(1.0, INK_DIM));
            let lp = center + d * (r + 13.0);
            let lr = Rect::from_center_size(lp, vec2(26.0, 11.0));
            if input.clicked(lr) {
                params.set(id, p.min + k as f32);
            }
            let col = if k == cur { Color32::WHITE } else if input.hovered(lr) { INK } else { INK_DIM };
            c.text(lp, Align2::CENTER_CENTER, m, FontId::proportional(6.6), col);
            if input.hovered(lr) {
                c.cursor(Cursor::PointingHand);
            }
        }
        chicken_head(c, center, r, pos_angle(cur));
        label(c, center + vec2(0.0, r + 14.0), Align2::CENTER_CENTER, name, 8.0, INK);
        if hover {
            c.cursor(if self.drag.is_some() { Cursor::Grabbing } else { Cursor::Grab });
            c.tooltip(format!("{name}: {}", params.text(id)));
        }
    }

    /// A chrome bat-handle toggle. `up` is the label for the up position,
    /// which means value 1 (or 0 when `inverted`, for the IN switches
    /// that drive a bypass parameter).
    #[allow(clippy::too_many_arguments)]
    fn bat(
        &mut self,
        c: &mut Canvas,
        input: &Input,
        params: &mut Params<'_>,
        id: u32,
        center: Pos2,
        name: &str,
        up: &str,
        down: &str,
        inverted: bool,
    ) {
        let hit = Rect::from_center_size(center, vec2(30.0, 34.0));
        let v = params.get(id) >= 0.5;
        if input.clicked(hit) {
            params.set(id, if v { 0.0 } else { 1.0 });
        }
        let is_up = v != inverted;
        // Hex nut and bezel.
        c.circle_filled(center + vec2(0.0, 1.2), 8.4, Color32::from_black_alpha(120));
        let hex: Vec<Pos2> = (0..6).map(|k| center + Vec2::angled(k as f32 * PI / 3.0 + PI / 6.0) * 8.0).collect();
        c.convex_polygon(&hex, Color32::from_rgb(176, 178, 180), Stroke::new(0.8, Color32::from_rgb(110, 112, 114)));
        c.circle_filled(center, 5.0, Color32::from_rgb(130, 132, 134));
        c.circle_filled(center, 3.6, Color32::from_rgb(60, 60, 62));
        // The lever, seen from the front at an angle.
        let dir = if is_up { -1.0 } else { 1.0 };
        let tip = center + vec2(0.0, 15.0 * dir);
        c.line_segment([center + vec2(1.2, 1.5), tip + vec2(1.2, 1.5)], Stroke::new(4.6, Color32::from_black_alpha(90)));
        c.line_segment([center, tip], Stroke::new(4.2, Color32::from_rgb(150, 152, 156)));
        c.line_segment([center + vec2(-0.8, 0.0), tip + vec2(-0.8, 0.0)], Stroke::new(1.4, Color32::from_rgb(236, 238, 240)));
        c.circle_filled(tip, 3.4, Color32::from_rgb(200, 202, 206));
        c.circle_filled(tip - vec2(1.0, 1.0), 1.5, Color32::WHITE);
        let ucol = if is_up { Color32::WHITE } else { INK_DIM };
        let dcol = if is_up { INK_DIM } else { Color32::WHITE };
        c.text(center - vec2(0.0, 23.0), Align2::CENTER_CENTER, up, FontId::proportional(6.8), ucol);
        c.text(center + vec2(0.0, 23.0), Align2::CENTER_CENTER, down, FontId::proportional(6.8), dcol);
        if !name.is_empty() {
            label(c, center + vec2(0.0, 34.0), Align2::CENTER_CENTER, name, 8.0, INK);
        }
        if input.hovered(hit) {
            c.cursor(Cursor::PointingHand);
            c.tooltip(format!("{}: {}", if name.is_empty() { up } else { name }, params.text(id)));
        }
    }

    /// A module plate with its title and, if it has one, an IN switch.
    fn module(&mut self, c: &mut Canvas, input: &Input, params: &mut Params<'_>, rect: Rect, title: &str, bypass: Option<u32>) {
        c.vgradient(rect, ENAMEL_TOP, ENAMEL_BOTTOM);
        c.image(IMG_ENAMEL, rect, Rect::from_xyxy(0.0, 0.0, rect.width() / 256.0, rect.height() / 256.0), Color32::from_black_alpha(60));
        // Bevel: light top-left, dark bottom-right.
        c.line_segment([rect.left_top(), rect.right_top()], Stroke::new(1.0, Color32::from_white_alpha(50)));
        c.line_segment([rect.left_top(), rect.left_bottom()], Stroke::new(1.0, Color32::from_white_alpha(30)));
        c.line_segment([rect.left_bottom(), rect.right_bottom()], Stroke::new(1.5, Color32::from_black_alpha(140)));
        c.line_segment([rect.right_top(), rect.right_bottom()], Stroke::new(1.5, Color32::from_black_alpha(140)));
        for p in [rect.left_top() + vec2(9.0, 9.0), rect.right_top() + vec2(-9.0, 9.0), rect.left_bottom() + vec2(9.0, -9.0), rect.right_bottom() + vec2(-9.0, -9.0)] {
            screw(c, p);
        }
        label(c, pos2(rect.center().x, rect.top() + 17.0), Align2::CENTER_CENTER, title, 9.5, INK);
        c.line_segment(
            [pos2(rect.left() + 20.0, rect.top() + 28.0), pos2(rect.right() - 20.0, rect.top() + 28.0)],
            Stroke::new(0.8, Color32::from_white_alpha(70)),
        );
        if let Some(id) = bypass {
            let on = params.get(id) < 0.5;
            let lp = pos2(rect.right() - 24.0, rect.top() + 17.0);
            lamp(c, lp, 3.2, GREEN_LAMP, if on { 1.0 } else { 0.0 });
            let hit = Rect::from_center_size(lp, vec2(18.0, 18.0));
            if input.clicked(hit) {
                params.set(id, if on { 1.0 } else { 0.0 });
            }
            if input.hovered(hit) {
                c.cursor(Cursor::PointingHand);
                c.tooltip(if on { "In (click to bypass this stage)" } else { "Bypassed (click to put it in)" });
            }
        }
    }

    /// A backlit VU meter; `pos` is the needle, 0 (left stop) to 1.
    fn vu(&self, c: &mut Canvas, rect: Rect, pos: f32, title: &str, note: &str) {
        // Aluminium bezel and glass.
        c.rect_filled(rect.translate(vec2(0.0, 2.0)), 6.0, Color32::from_black_alpha(140));
        c.image(IMG_BRUSHED, rect, Rect::from_xyxy(0.0, 0.0, 1.0, 1.0), ALU);
        c.rect_stroke(rect, 6.0, Stroke::new(1.0, Color32::from_rgb(90, 92, 94)));
        let face = rect.shrink(9.0);
        c.rect_filled(face, 3.0, Color32::from_rgb(30, 26, 20));
        let inner = face.shrink(2.0);
        c.gradient(inner, false, &[(0.0, shade(METER_FACE, 0.82)), (0.45, METER_FACE), (1.0, shade(METER_FACE, 0.72))]);
        // Scale: VU marks, linear in voltage as on the real meter.
        let pivot = pos2(inner.center().x, inner.bottom() + inner.height() * 0.55);
        let radius = inner.height() * 1.18;
        let half = 0.82f32;
        let at = |u: f32| -PI / 2.0 - half + 2.0 * half * u.clamp(-0.03, 1.03);
        let u_of = |db: f32| (10f32.powf(db / 20.0) - 0.1) / (10f32.powf(3.0 / 20.0) - 0.1);
        c.push_clip(inner);
        c.arc(pivot, radius - 6.0, at(0.0), at(u_of(0.0)), Stroke::new(1.2, METER_INK));
        c.arc(pivot, radius - 6.0, at(u_of(0.0)), at(1.0), Stroke::new(4.0, METER_RED));
        for (db, txt) in [(-20.0, "20"), (-10.0, "10"), (-7.0, "7"), (-5.0, "5"), (-3.0, "3"), (-2.0, "2"), (-1.0, "1"), (0.0, "0"), (1.0, "1"), (2.0, "2"), (3.0, "3")] {
            let a = at(u_of(db));
            let d = Vec2::angled(a);
            let col = if db > 0.0 { METER_RED } else { METER_INK };
            c.line_segment([pivot + d * (radius - 8.0), pivot + d * (radius + 1.0)], Stroke::new(1.1, col));
            c.text(pivot + d * (radius + 9.0), Align2::CENTER_CENTER, txt, FontId::proportional(8.0), col);
        }
        for db in [-15.0f32, -4.0, -0.5, 0.5, 1.5, 2.5] {
            let d = Vec2::angled(at(u_of(db)));
            c.line_segment([pivot + d * (radius - 7.0), pivot + d * (radius - 2.0)], Stroke::new(0.8, METER_INK));
        }
        c.text(pos2(inner.left() + 12.0, inner.top() + 12.0), Align2::LEFT_CENTER, "-", FontId::proportional(10.0), METER_INK);
        c.text(pos2(inner.right() - 12.0, inner.top() + 12.0), Align2::RIGHT_CENTER, "+", FontId::proportional(10.0), METER_RED);
        c.text(pos2(inner.center().x, inner.bottom() - 26.0), Align2::CENTER_CENTER, "VU", FontId::proportional(14.0), METER_INK);
        c.text(pos2(inner.center().x, inner.bottom() - 11.0), Align2::CENTER_CENTER, note, FontId::proportional(6.5), shade(METER_INK, 1.6));
        // Needle with its shadow.
        let d = Vec2::angled(at(pos));
        let tip = pivot + d * (radius - 2.0);
        let from = pivot + d * (inner.height() * 0.62);
        c.line_segment([from + vec2(2.0, 2.0), tip + vec2(2.0, 2.0)], Stroke::new(1.2, Color32::from_black_alpha(50)));
        c.line_segment([from, tip], Stroke::new(1.3, Color32::from_rgb(20, 16, 12)));
        c.pop_clip();
        // Backlight warmth and glass glare.
        c.gradient(inner, true, &[(0.0, Color32::from_black_alpha(40)), (0.5, Color32::TRANSPARENT), (1.0, Color32::from_black_alpha(40))]);
        let glare = Rect::from_min_max(inner.left_top(), pos2(inner.right(), inner.top() + inner.height() * 0.35));
        c.vgradient(glare, Color32::from_white_alpha(46), Color32::TRANSPARENT);
        label(c, pos2(rect.center().x, rect.bottom() + 11.0), Align2::CENTER_CENTER, title, 8.5, INK);
    }
}

impl Editor for Face {
    fn size(&self) -> (f32, f32) {
        (W, H)
    }

    fn scale(&self) -> f32 {
        0.95
    }

    fn draw(&mut self, c: &mut Canvas, input: &Input, params: &mut Params<'_>) {
        if !c.has_image(IMG_BRUSHED) {
            let t = self.textures.get_or_insert_with(|| (brushed(512, 64), walnut(48, 512), enamel(256, 256)));
            c.upload_image(IMG_BRUSHED, 512, 64, &t.0);
            c.upload_image(IMG_WOOD, 48, 512, &t.1);
            c.upload_image(IMG_ENAMEL, 256, 256, &t.2);
            self.textures = None;
        }

        // Meter ballistics (about 300 ms, as a VU).
        let dt = if self.last_time > 0.0 { (input.time - self.last_time).clamp(0.0, 0.25) as f32 } else { 0.0 };
        self.last_time = input.time;
        let k = 1.0 - (-dt / 0.3).exp();
        let peak = f32::from_bits(self.meters.out.swap(0, Ordering::Relaxed));
        let peak = if peak.is_finite() { peak } else { 0.0 };
        // 0 VU = -14 dBFS.
        let out_db = 20.0 * peak.max(1e-6).log10() + 14.0;
        let u_of = |db: f32| (10f32.powf(db.clamp(-40.0, 6.0) / 20.0) - 0.1) / (10f32.powf(3.0 / 20.0) - 0.1);
        self.out_vu += (u_of(out_db) - self.out_vu) * k;
        let gr = f32::from_bits(self.meters.gr.load(Ordering::Relaxed));
        let gr = if gr.is_finite() { gr } else { 0.0 };
        self.gr_vu += (u_of(-gr) - self.gr_vu) * k;
        let hf = f32::from_bits(self.meters.hf.load(Ordering::Relaxed));
        let hf = if hf.is_finite() { hf } else { 0.0 };
        self.hf_lamp += (hf.min(12.0) - self.hf_lamp) * (1.0 - (-dt / 0.08).exp());
        if peak > 1e-5 || gr > 0.05 || self.out_vu > 0.001 {
            c.repaint_after(1.0 / 30.0);
        }

        // Cabinet: walnut cheeks either side.
        let all = Rect::from_xyxy(0.0, 0.0, W, H);
        c.rect_filled(all, 4.0, Color32::from_rgb(16, 16, 17));
        for x in [0.0, W - 28.0] {
            let r = Rect::from_xyxy(x, 0.0, x + 28.0, H);
            c.image(IMG_WOOD, r, Rect::from_xyxy(0.0, 0.0, 28.0 / 48.0, H / 512.0), Color32::WHITE);
            c.hgradient(r, Color32::from_black_alpha(70), Color32::from_black_alpha(10));
            c.rect_stroke(r, 0.0, Stroke::new(1.0, Color32::from_black_alpha(160)));
        }

        // Header: brushed aluminium name plate.
        let head = Rect::from_xyxy(28.0, 0.0, W - 28.0, 54.0);
        c.image(IMG_BRUSHED, head, Rect::from_xyxy(0.0, 0.0, 1.0, 1.0), ALU);
        c.line_segment([head.left_bottom(), head.right_bottom()], Stroke::new(2.0, Color32::from_black_alpha(160)));
        for p in [pos2(42.0, 14.0), pos2(42.0, 40.0), pos2(W - 42.0, 14.0), pos2(W - 42.0, 40.0)] {
            screw(c, p);
        }
        c.text(pos2(66.0, 24.0), Align2::LEFT_CENTER, "CUTROOM", FontId::proportional(24.0), Color32::from_white_alpha(140));
        c.text(pos2(66.0, 23.0), Align2::LEFT_CENTER, "CUTROOM", FontId::proportional(24.0), Color32::from_rgb(34, 36, 40));
        c.text(pos2(67.0, 43.0), Align2::LEFT_CENTER, "DISC TRANSFER CONSOLE  ·  TYPE 65", FontId::proportional(7.5), Color32::from_rgb(70, 72, 76));
        // Power: the slot's bypass, with its pilot lamp.
        let on = !params.bypassed();
        let pl = pos2(W - 80.0, 27.0);
        lamp(c, pl, 6.0, RED_LAMP, if on { 1.0 } else { 0.0 });
        c.text(pl + vec2(-16.0, 0.0), Align2::RIGHT_CENTER, "POWER", FontId::proportional(7.5), Color32::from_rgb(60, 62, 66));
        let hit = Rect::from_center_size(pl, vec2(24.0, 24.0));
        if input.clicked(hit) {
            params.set_bypassed(on);
        }
        if input.hovered(hit) {
            c.cursor(Cursor::PointingHand);
            c.tooltip(if on { "On (click to bypass)" } else { "Bypassed (click to turn on)" });
        }

        // Meter bridge.
        let bridge = Rect::from_xyxy(28.0, 54.0, W - 28.0, 200.0);
        c.vgradient(bridge, Color32::from_rgb(34, 34, 37), BRIDGE);
        c.line_segment([bridge.left_bottom(), bridge.right_bottom()], Stroke::new(2.0, Color32::from_black_alpha(200)));
        let west = params.get(CHAIN) < 0.5;
        self.vu(c, Rect::from_xyxy(56.0, 64.0, 296.0, 182.0), self.gr_vu, "GAIN REDUCTION", if west { "VARIABLE-MU" } else { "CUTTING LIMITER" });
        self.vu(c, Rect::from_xyxy(W - 296.0, 64.0, W - 56.0, 182.0), self.out_vu, "OUTPUT", "0 VU = -14 dBFS");

        // Chain selector: a two-way rotary with pilot lamps.
        let sc = pos2(W / 2.0, 112.0);
        let left = Rect::from_center_size(sc + vec2(-118.0, -6.0), vec2(150.0, 28.0));
        let right = Rect::from_center_size(sc + vec2(118.0, -6.0), vec2(150.0, 28.0));
        if input.clicked(left) {
            params.set(CHAIN, 0.0);
        }
        if input.clicked(right) {
            params.set(CHAIN, 1.0);
        }
        let knob_hit = Rect::from_center_size(sc, vec2(64.0, 64.0));
        if input.clicked(knob_hit) {
            params.set(CHAIN, if west { 1.0 } else { 0.0 });
        }
        if input.hovered(left) || input.hovered(right) {
            c.cursor(Cursor::PointingHand);
        }
        if input.hovered(knob_hit) {
            c.cursor(Cursor::PointingHand);
            c.tooltip("Chain: click to switch");
        }
        c.circle_filled(sc, 34.0, Color32::from_rgb(12, 12, 13));
        c.circle_stroke(sc, 34.0, Stroke::new(1.0, Color32::from_rgb(70, 70, 74)));
        for a in [-PI / 2.0 - 0.75, -PI / 2.0 + 0.75] {
            let d = Vec2::angled(a);
            c.line_segment([sc + d * 36.0, sc + d * 42.0], Stroke::new(1.4, INK));
        }
        chicken_head(c, sc, 30.0, if west { -PI / 2.0 - 0.75 } else { -PI / 2.0 + 0.75 });
        lamp(c, sc + vec2(-70.0, -6.0), 4.5, AMBER, if west { 1.0 } else { 0.0 });
        lamp(c, sc + vec2(70.0, -6.0), 4.5, AMBER, if west { 0.0 } else { 1.0 });
        let wc = if west { Color32::WHITE } else { INK_DIM };
        let lc = if west { INK_DIM } else { Color32::WHITE };
        label(c, sc + vec2(-84.0, -10.0), Align2::RIGHT_CENTER, "WEST COAST '65", 10.0, wc);
        label(c, sc + vec2(-84.0, 4.0), Align2::RIGHT_CENTER, "HOLLYWOOD TOWER", 6.5, INK_DIM);
        label(c, sc + vec2(84.0, -10.0), Align2::LEFT_CENTER, "LONDON '65", 10.0, lc);
        label(c, sc + vec2(84.0, 4.0), Align2::LEFT_CENTER, "CUTTING ROOM", 6.5, INK_DIM);
        label(c, sc + vec2(0.0, -48.0), Align2::CENTER_CENTER, "CHAIN", 8.5, INK);
        // Cutter HF-limit lamps: one per 1.5 dB.
        label(c, pos2(W / 2.0, 168.0), Align2::CENTER_CENTER, "CUTTER HF LIMIT", 7.0, INK_DIM);
        for i in 0..8 {
            let x = W / 2.0 - 70.0 + i as f32 * 20.0;
            let lit = ((self.hf_lamp - i as f32 * 1.5) / 1.5).clamp(0.0, 1.0);
            let col = if i < 5 { AMBER } else { RED_LAMP };
            c.rect_filled(Rect::from_center_size(pos2(x, 184.0), vec2(14.0, 6.0)), 1.5, Color32::from_rgb(40, 38, 36));
            c.rect_filled(Rect::from_center_size(pos2(x, 184.0), vec2(12.0, 4.0)), 1.0, shade(col, 0.22 + 0.78 * lit));
            if lit > 0.05 {
                c.rect_filled(Rect::from_center_size(pos2(x, 184.0), vec2(18.0, 10.0)), 3.0, col.gamma_multiply(0.15 * lit));
            }
        }

        // The modules.
        let (y0, y1) = (206.0, H - 6.0);
        let widths = [140.0, 300.0, 135.0, 175.0, 115.0, 135.0, 107.0];
        let mut xs = [0.0f32; 8];
        xs[0] = 34.0;
        for i in 0..7 {
            xs[i + 1] = xs[i] + widths[i];
        }
        let r1 = y0 + 62.0;
        let r2 = y0 + 140.0;
        let r3 = y0 + 214.0;
        let kr = 16.0;

        // Tape.
        let x = xs[0];
        self.module(c, input, params, Rect::from_xyxy(x, y0, xs[1] - 2.0, y1), "TAPE", Some(BYPASS_TAPE));
        self.knob(c, input, params, TAPE_DRIVE, pos2(x + 38.0, r1), kr, "DRIVE");
        self.knob(c, input, params, HEAD_BUMP, pos2(x + 101.0, r1), kr, "HEAD BUMP");
        self.knob(c, input, params, FLUTTER, pos2(x + 38.0, r2), kr, "WOW & FLUT");
        self.knob(c, input, params, HISS, pos2(x + 101.0, r2), kr, "HISS");
        self.selector(c, input, params, MACHINE, pos2(x + 38.0, r3 + 2.0), 12.0, "MACHINE", &["US", "UK", "SOLID"]);
        self.bat(c, input, params, TAPE_SPEED, pos2(x + 101.0, r3 - 6.0), "SPEED", "30 IPS", "15 IPS", false);

        // Program EQ.
        let x = xs[1];
        self.module(c, input, params, Rect::from_xyxy(x, y0, xs[2] - 2.0, y1), "PROGRAM EQUALIZER", Some(BYPASS_EQ));
        let col = |k: usize| x + 40.0 + 73.0 * k as f32;
        self.selector(c, input, params, LOW_FREQ, pos2(col(0), r1), 13.0, "LOW FREQ", &["20", "30", "60", "100"]);
        self.knob(c, input, params, LOW_BOOST, pos2(col(1), r1), kr, "BOOST");
        self.knob(c, input, params, LOW_CUT, pos2(col(2), r1), kr, "ATTEN");
        self.knob(c, input, params, VALVE, pos2(col(3), r1), kr, "VALVE");
        self.selector(c, input, params, HIGH_FREQ, pos2(col(0), r2), 13.0, "HIGH FREQ", &["3", "4", "5", "8", "10", "12", "16"]);
        self.knob(c, input, params, HIGH_BOOST, pos2(col(1), r2), kr, "BOOST");
        self.knob(c, input, params, BANDWIDTH, pos2(col(2), r2), kr, "BANDWIDTH");
        self.selector(c, input, params, HIGH_CUT_FREQ, pos2(col(0), r3), 13.0, "ATTEN SEL", &["5", "10", "20"]);
        self.knob(c, input, params, HIGH_CUT, pos2(col(1), r3), kr, "ATTEN");
        label(c, pos2(col(3), r2 - 6.0), Align2::CENTER_CENTER, "LOW: CPS", 6.5, INK_DIM);
        label(c, pos2(col(3), r2 + 6.0), Align2::CENTER_CENTER, "HIGH: KCS", 6.5, INK_DIM);

        // Chamber: send and return, ahead of the limiter.
        let x = xs[2];
        self.module(c, input, params, Rect::from_xyxy(x, y0, xs[3] - 2.0, y1), "CHAMBER", Some(BYPASS_CHAMBER));
        self.knob(c, input, params, CHAMBER_RETURN, pos2(x + 36.0, r1), kr, "RETURN");
        self.knob(c, input, params, DECAY, pos2(x + 97.0, r1), kr, "DECAY");
        self.knob(c, input, params, PREDELAY, pos2(x + 36.0, r2), kr, "PRE-DELAY");
        self.knob(c, input, params, TONE, pos2(x + 97.0, r2), kr, "TONE");
        label(c, pos2(x + 66.0, r3 - 14.0), Align2::CENTER_CENTER, "SEND: MONO SUM", 6.5, INK_DIM);
        label(c, pos2(x + 66.0, r3 - 2.0), Align2::CENTER_CENTER, "RETURN: 2 MICS", 6.5, INK_DIM);

        // Limiter: its controls follow the chain.
        let x = xs[3];
        let name = if west { "VARIABLE-MU LIMITER" } else { "CUTTING LIMITER" };
        self.module(c, input, params, Rect::from_xyxy(x, y0, xs[4] - 2.0, y1), name, Some(BYPASS_LIMITER));
        self.knob(c, input, params, LIM_INPUT, pos2(x + 48.0, r1), kr, "INPUT");
        self.knob(c, input, params, LIM_OUTPUT, pos2(x + 126.0, r1), kr, "OUTPUT");
        if west {
            self.knob(c, input, params, THRESHOLD, pos2(x + 48.0, r2), kr, "THRESHOLD");
            self.selector(c, input, params, TIME, pos2(x + 126.0, r2), 13.0, "TIME CONST", &["1", "2", "3", "4", "5", "6"]);
            self.bat(c, input, params, LINK, pos2(x + 87.0, r3 - 6.0), "LINK", "M-S", "L-R", false);
        } else {
            self.selector(c, input, params, RECOVERY, pos2(x + 48.0, r2), 13.0, "RECOVERY", &["1", "2", "3", "4", "5", "6"]);
            self.selector(c, input, params, WEIGHTING, pos2(x + 126.0, r2), 13.0, "WEIGHTING", &["0", "1", "2", "3", "4"]);
            self.bat(c, input, params, ATTACK, pos2(x + 48.0, r3 - 6.0), "OPERATE", "FAST", "SLOW", false);
            self.bat(c, input, params, LINK, pos2(x + 126.0, r3 - 6.0), "LINK", "M-S", "L-R", false);
        }

        // Space.
        let x = xs[4];
        self.module(c, input, params, Rect::from_xyxy(x, y0, xs[5] - 2.0, y1), "SPACE", None);
        let cx = x + 56.0;
        self.knob(c, input, params, WIDTH, pos2(cx, r1), kr, "WIDTH");
        self.knob(c, input, params, WIDTH_ABOVE, pos2(cx, r2), kr, "WIDTH ABOVE");
        self.knob(c, input, params, SIDE_AIR, pos2(cx, r3 - 4.0), kr, "SIDE AIR");

        // Cut.
        let x = xs[5];
        self.module(c, input, params, Rect::from_xyxy(x, y0, xs[6] - 2.0, y1), "CUT", Some(BYPASS_CUT));
        self.selector(c, input, params, MONO_BASS, pos2(x + 66.0, r1 + 4.0), 13.0, "MONO BASS", &["OFF", "30", "70", "250", "700"]);
        self.knob(c, input, params, HF_LIMIT, pos2(x + 36.0, r2), kr, "HF LIMIT");
        self.bat(c, input, params, LATHE, pos2(x + 98.0, r2 - 6.0), "LATHE", "HI-FI", "COMMERCIAL", false);
        self.bat(c, input, params, FORMAT, pos2(x + 36.0, r3 - 6.0), "FORMAT", "45", "LP", false);
        self.bat(c, input, params, PLAYBACK, pos2(x + 98.0, r3 - 6.0), "PLAYBACK", "ON", "OFF", false);

        // Output.
        let x = xs[6];
        self.module(c, input, params, Rect::from_xyxy(x, y0, xs[7], y1), "OUTPUT", None);
        let cx = x + 53.0;
        self.knob(c, input, params, TRIM, pos2(cx, r1), kr, "TRIM");
        self.bat(c, input, params, MONO_OUT, pos2(cx, r2 + 4.0), "", "MONO", "STEREO", false);
        label(c, pos2(cx, r3 + 10.0), Align2::CENTER_CENTER, "MODEL 65", 6.5, INK_DIM);
    }
}
