//! Ambit's own panel: a 1970s two-unit rack processor, not a console
//! module. Black anodised faceplate on brushed silver rack ears, an amber
//! edgewise meter for the side-to-mid balance with the auto target marked,
//! a green ladder for the conditioning level, phase, alarm and clip lamps
//! with a reset button, machined aluminium knobs, black toggles and a lit
//! IN push-button.
//!
//! Textures are drawn in code. Parameters move only through [`Params`].

use std::f32::consts::PI;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::Arc;

use af2_plugin::editor::*;

use crate::id::*;

pub const W: f32 = 960.0;
pub const H: f32 = 210.0;

/// What the audio side shows the panel, as f32 bits.
#[derive(Default)]
pub struct Meters {
    /// Output side energy relative to mid, dB.
    pub ratio: AtomicU32,
    /// Conditioning level in use, 0..1.5.
    pub gain: AtomicU32,
    /// Phase warning, 0 safe, 1 at the edge, above 1 past it (held max).
    pub warn: AtomicU32,
    /// The latched protect alarm and clip lamp.
    pub alarm: AtomicBool,
    pub clip: AtomicBool,
    /// The panel's RESET button, for the audio side to act on.
    pub reset: AtomicBool,
}

impl Meters {
    pub fn store(&self, ratio_db: f32, gain: f32, warn: f32) {
        self.ratio.store(ratio_db.to_bits(), Ordering::Relaxed);
        self.gain.store(gain.to_bits(), Ordering::Relaxed);
        if warn.is_finite() {
            self.warn.fetch_max(warn.max(0.0).to_bits(), Ordering::Relaxed);
        }
    }

    pub fn store_latches(&self, alarm: bool, clip: bool) {
        self.alarm.store(alarm, Ordering::Relaxed);
        self.clip.store(clip, Ordering::Relaxed);
    }

    /// True once after the panel asked for a reset.
    pub fn take_reset(&self) -> bool {
        self.reset.swap(false, Ordering::Relaxed)
    }
}

const INK: Color32 = Color32::from_rgb(226, 226, 222);
const INK_DIM: Color32 = Color32::from_rgb(150, 152, 154);
const AMBER: Color32 = Color32::from_rgb(255, 178, 80);
const GREEN: Color32 = Color32::from_rgb(90, 235, 110);
const RED: Color32 = Color32::from_rgb(255, 60, 40);

const IMG_BRUSHED: u32 = 1;

fn shade(c: Color32, k: f32) -> Color32 {
    let f = |v: u8| (v as f32 * k).clamp(0.0, 255.0) as u8;
    Color32::from_rgb(f(c.r()), f(c.g()), f(c.b()))
}

fn hash(x: u32, y: u32, seed: u32) -> f32 {
    let mut h = x.wrapping_mul(374_761_393) ^ y.wrapping_mul(668_265_263) ^ seed.wrapping_mul(2_246_822_519);
    h = (h ^ (h >> 13)).wrapping_mul(1_274_126_177);
    h ^= h >> 16;
    (h & 0xffff) as f32 / 65535.0
}

/// Fine horizontal brushing, grey, tinted per use.
fn brushed(w: u32, h: u32) -> Vec<u8> {
    let mut v = Vec::with_capacity((w * h * 4) as usize);
    for y in 0..h {
        let row = hash(0, y, 7);
        for x in 0..w {
            let streak = hash(x / 23, y, 11);
            let l = (205.0 + 30.0 * (row - 0.5) + 14.0 * (streak - 0.5) + 6.0 * (hash(x, y, 13) - 0.5)).clamp(0.0, 255.0) as u8;
            v.extend_from_slice(&[l, l, l, 255]);
        }
    }
    v
}

fn label(c: &mut Canvas, p: Pos2, align: Align2, text: &str, size: f32, color: Color32) {
    c.text(p + vec2(0.0, 0.8), align, text, FontId::proportional(size), Color32::from_black_alpha(160));
    c.text(p, align, text, FontId::proportional(size), color);
}

fn lamp(c: &mut Canvas, p: Pos2, r: f32, color: Color32, on: f32) {
    let on = on.clamp(0.0, 1.0);
    c.circle_filled(p, r + 2.4, Color32::from_rgb(120, 122, 124));
    c.circle_filled(p, r + 1.3, Color32::from_rgb(14, 14, 15));
    if on > 0.02 {
        c.circle_filled(p, r * 2.8, color.gamma_multiply(0.2 * on));
    }
    c.circle_filled(p, r, shade(color, 0.22 + 0.78 * on));
    c.circle_filled(p - vec2(r * 0.3, r * 0.35), r * 0.36, Color32::from_white_alpha((50.0 + 160.0 * on) as u8));
}

const START: f32 = PI * 0.75;
const SWEEP: f32 = PI * 1.5;

/// A machined aluminium knob: knurled skirt, brushed top, black index.
fn alu_knob(c: &mut Canvas, center: Pos2, r: f32, n: f32) {
    c.circle_filled(center + vec2(0.0, 3.0), r + 2.5, Color32::from_black_alpha(150));
    c.circle_filled(center, r + 1.0, Color32::from_rgb(70, 72, 74));
    c.circle_filled(center, r, Color32::from_rgb(150, 152, 156));
    let knurls = (r * 2.2) as usize;
    for k in 0..knurls {
        let a = k as f32 / knurls as f32 * PI * 2.0;
        let d = Vec2::angled(a);
        let light = 0.5 + 0.5 * (a + PI * 0.75).sin();
        let col = Color32::from_gray((90.0 + 80.0 * light) as u8);
        c.line_segment([center + d * (r * 0.84), center + d * (r - 0.4)], Stroke::new(1.0, col));
    }
    let top = r * 0.8;
    c.circle_filled(center, top + 0.8, Color32::from_rgb(96, 98, 102));
    c.circle_filled(center, top, Color32::from_rgb(196, 198, 202));
    // Turned rings, catching light on the upper left.
    let rings = (top / 1.6) as usize;
    for k in 1..rings {
        let rr = top * k as f32 / rings as f32;
        let g = (180.0 + 40.0 * hash(k as u32, 1, 3)) as u8;
        c.circle_stroke(center, rr, Stroke::new(0.5, Color32::from_gray(g).gamma_multiply(0.5)));
    }
    c.circle_filled(center - vec2(top * 0.3, top * 0.35), top * 0.45, Color32::from_white_alpha(40));
    let d = Vec2::angled(START + SWEEP * n);
    c.line_segment([center + d * (top * 0.3), center + d * (top - 1.0)], Stroke::new(2.2, Color32::from_rgb(16, 16, 18)));
    c.circle_filled(center + d * (r * 0.93), 1.4, Color32::from_rgb(20, 20, 22));
}

pub struct Face {
    meters: Arc<Meters>,
    texture: Option<Vec<u8>>,
    needle: f32,
    ladder: f32,
    warn: f32,
    last_time: f64,
}

impl Face {
    pub fn new(meters: Arc<Meters>) -> Face {
        Face { meters, texture: None, needle: -20.0, ladder: 0.0, warn: 0.0, last_time: 0.0 }
    }

    #[allow(clippy::too_many_arguments)]
    fn knob(&mut self, c: &mut Canvas, input: &Input, params: &mut Params<'_>, id: u32, center: Pos2, r: f32, name: &str, marks: &[&str]) {
        let hit = Rect::from_center_size(center, vec2(r * 2.6, r * 2.6));
        let active = controls::knob(input, params, id, hit, 0.004);
        let hover = input.hovered(hit);
        let n = marks.len().max(2);
        for k in 0..11 {
            let a = START + SWEEP * k as f32 / 10.0;
            let d = Vec2::angled(a);
            let long = k % 5 == 0;
            let (r0, r1) = if long { (r + 4.0, r + 9.0) } else { (r + 4.5, r + 7.0) };
            c.line_segment([center + d * r0, center + d * r1], Stroke::new(1.0, INK_DIM));
        }
        for (k, m) in marks.iter().enumerate() {
            let a = START + SWEEP * k as f32 / (n - 1) as f32;
            c.text(center + Vec2::angled(a) * (r + 16.0), Align2::CENTER_CENTER, m, FontId::proportional(7.0), INK_DIM);
        }
        alu_knob(c, center, r, params.normalized(id));
        label(c, center + vec2(0.0, r + 22.0), Align2::CENTER_CENTER, name, if r > 20.0 { 9.5 } else { 8.0 }, INK);
        let value = params.text(id);
        if active || hover {
            c.text(center + vec2(0.0, r + 33.0), Align2::CENTER_CENTER, &value, FontId::monospace(7.5), AMBER);
        }
        if active {
            c.cursor(Cursor::Grabbing);
        } else if hover {
            c.cursor(Cursor::Grab);
            c.tooltip(format!("{name}: {value}"));
        }
    }

    /// A black paddle toggle: up is on.
    #[allow(clippy::too_many_arguments)]
    fn toggle(&mut self, c: &mut Canvas, input: &Input, params: &mut Params<'_>, id: u32, center: Pos2, name: &str, up: &str, down: &str) {
        let hit = Rect::from_center_size(center, vec2(30.0, 38.0));
        let on = params.get(id) >= 0.5;
        if input.clicked(hit) {
            params.set(id, if on { 0.0 } else { 1.0 });
        }
        let plate = Rect::from_center_size(center, vec2(16.0, 26.0));
        c.rect_filled(plate.translate(vec2(0.0, 1.5)), 3.0, Color32::from_black_alpha(140));
        c.rect_filled(plate, 3.0, Color32::from_rgb(150, 152, 156));
        c.rect_filled(plate.shrink(2.0), 2.0, Color32::from_rgb(10, 10, 11));
        let dir = if on { -1.0 } else { 1.0 };
        let paddle = Rect::from_center_size(center + vec2(0.0, 6.0 * dir), vec2(9.0, 14.0));
        c.rect_filled(paddle.translate(vec2(1.0, 2.0)), 2.0, Color32::from_black_alpha(120));
        c.vgradient(paddle, Color32::from_rgb(70, 70, 74), Color32::from_rgb(24, 24, 26));
        c.line_segment(
            [paddle.left_top() + vec2(1.5, if on { 1.5 } else { paddle.height() - 1.5 }), paddle.right_top() + vec2(-1.5, if on { 1.5 } else { paddle.height() - 1.5 })],
            Stroke::new(1.0, Color32::from_white_alpha(70)),
        );
        let (uc, dc) = if on { (INK, INK_DIM) } else { (INK_DIM, INK) };
        c.text(center - vec2(0.0, 21.0), Align2::CENTER_CENTER, up, FontId::proportional(7.0), uc);
        c.text(center + vec2(0.0, 21.0), Align2::CENTER_CENTER, down, FontId::proportional(7.0), dc);
        label(c, center + vec2(0.0, 34.0), Align2::CENTER_CENTER, name, 8.0, INK);
        if input.hovered(hit) {
            c.cursor(Cursor::PointingHand);
        }
    }

    /// The amber edgewise meter: side energy relative to mid, -20..0 dB.
    fn meter(&self, c: &mut Canvas, rect: Rect, target_db: f32, auto: bool) {
        c.rect_filled(rect.translate(vec2(0.0, 2.0)), 4.0, Color32::from_black_alpha(160));
        c.image(IMG_BRUSHED, rect, Rect::from_xyxy(0.0, 0.0, 0.6, 0.5), Color32::from_rgb(190, 192, 196));
        c.rect_stroke(rect, 4.0, Stroke::new(1.0, Color32::from_rgb(60, 62, 64)));
        let win = rect.shrink(7.0);
        c.rect_filled(win, 2.0, Color32::from_rgb(8, 8, 8));
        let face = win.shrink(2.0);
        c.gradient(face, false, &[(0.0, Color32::from_rgb(214, 132, 40)), (0.35, Color32::from_rgb(255, 196, 108)), (0.7, Color32::from_rgb(250, 182, 90)), (1.0, Color32::from_rgb(180, 100, 30))]);
        c.push_clip(face);
        let x_of = |db: f32| face.left() + 16.0 + (face.width() - 32.0) * ((db + 20.0) / 20.0).clamp(-0.02, 1.02);
        let ink = Color32::from_rgb(40, 22, 8);
        let base = face.top() + face.height() * 0.58;
        c.line_segment([pos2(x_of(-20.0), base), pos2(x_of(0.0), base)], Stroke::new(1.0, ink));
        // Past 0 dB the side outweighs the mid: a mono fold loses level.
        c.rect_filled(Rect::from_xyxy(x_of(-3.0), base - 2.5, x_of(0.0), base), 0.0, Color32::from_rgb(170, 30, 20));
        for db in -20i32..=0 {
            let x = x_of(db as f32);
            let long = db % 5 == 0 || db == -3;
            c.line_segment([pos2(x, base), pos2(x, base - if long { 10.0 } else { 5.0 })], Stroke::new(if long { 1.1 } else { 0.7 }, ink));
            if long {
                c.text(pos2(x, base - 18.0), Align2::CENTER_CENTER, format!("{}", db.abs()), FontId::proportional(8.5), ink);
            }
        }
        c.text(pos2(face.left() + 6.0, base + 11.0), Align2::LEFT_CENTER, "NARROW", FontId::proportional(6.5), ink);
        c.text(pos2(face.right() - 6.0, base + 11.0), Align2::RIGHT_CENTER, "WIDE", FontId::proportional(6.5), ink);
        c.text(pos2(face.center().x, base + 11.0), Align2::CENTER_CENTER, "SIDE / MID  dB", FontId::proportional(7.0), ink);
        // The auto target.
        let tx = x_of(target_db);
        let tcol = if auto { Color32::from_rgb(150, 20, 10) } else { Color32::from_rgb(150, 20, 10).gamma_multiply(0.35) };
        c.convex_polygon(&[pos2(tx - 4.0, face.top() + 1.0), pos2(tx + 4.0, face.top() + 1.0), pos2(tx, face.top() + 7.0)], tcol, Stroke::new(0.0, Color32::TRANSPARENT));
        // The vertical needle of an edgewise movement.
        let nx = x_of(self.needle);
        c.line_segment([pos2(nx + 1.5, face.top() + 4.0), pos2(nx + 1.5, face.bottom())], Stroke::new(1.4, Color32::from_black_alpha(50)));
        c.line_segment([pos2(nx, face.top() + 3.0), pos2(nx, face.bottom())], Stroke::new(1.5, Color32::from_rgb(14, 10, 6)));
        // Glass glare.
        c.rect_filled(Rect::from_xyxy(face.left(), face.top(), face.right(), face.top() + face.height() * 0.22), 0.0, Color32::from_white_alpha(26));
        c.pop_clip();
    }
}

impl Editor for Face {
    fn size(&self) -> (f32, f32) {
        (W, H)
    }

    fn scale(&self) -> f32 {
        1.0
    }

    fn draw(&mut self, c: &mut Canvas, input: &Input, params: &mut Params<'_>) {
        if !c.has_image(IMG_BRUSHED) {
            let t = self.texture.get_or_insert_with(|| brushed(512, 64));
            c.upload_image(IMG_BRUSHED, 512, 64, t);
            self.texture = None;
        }
        let dt = if self.last_time > 0.0 { (input.time - self.last_time).clamp(0.0, 0.25) as f32 } else { 0.0 };
        self.last_time = input.time;
        let ratio = f32::from_bits(self.meters.ratio.load(Ordering::Relaxed));
        let ratio = if ratio.is_finite() { ratio.clamp(-24.0, 3.0) } else { -24.0 };
        let gain = f32::from_bits(self.meters.gain.load(Ordering::Relaxed));
        let gain = if gain.is_finite() { gain } else { 0.0 };
        let warn = f32::from_bits(self.meters.warn.swap(0, Ordering::Relaxed));
        let warn = if warn.is_finite() { warn } else { 0.0 };
        self.needle += (ratio - self.needle) * (1.0 - (-dt / 0.15).exp());
        self.ladder += (gain - self.ladder) * (1.0 - (-dt / 0.06).exp());
        self.warn = if warn > self.warn { warn } else { self.warn + (warn - self.warn) * (1.0 - (-dt / 0.4).exp()) };
        if ratio > -23.0 || self.ladder > 0.001 || self.warn > 0.01 {
            c.repaint_after(1.0 / 30.0);
        }
        let bypass = params.get(BYPASS) >= 0.5;
        let auto = params.get(AUTO) >= 0.5;

        // Rack ears: brushed silver with oval slots.
        c.rect_filled(Rect::from_xyxy(0.0, 0.0, W, H), 0.0, Color32::from_rgb(12, 12, 13));
        for x in [0.0, W - 34.0] {
            let ear = Rect::from_xyxy(x, 0.0, x + 34.0, H);
            c.image(IMG_BRUSHED, ear, Rect::from_xyxy(0.0, 0.0, 0.07, 1.0), Color32::from_rgb(210, 212, 216));
            c.hgradient(ear, Color32::from_black_alpha(if x == 0.0 { 10 } else { 60 }), Color32::from_black_alpha(if x == 0.0 { 60 } else { 10 }));
            for y in [38.0, H - 38.0] {
                let slot = Rect::from_center_size(pos2(x + 17.0, y), vec2(10.0, 22.0));
                c.rect_filled(slot, 5.0, Color32::from_rgb(10, 10, 10));
                c.rect_stroke(slot, 5.0, Stroke::new(1.0, Color32::from_white_alpha(60)));
            }
        }
        // Black anodised faceplate.
        let plate = Rect::from_xyxy(34.0, 0.0, W - 34.0, H);
        c.vgradient(plate, Color32::from_rgb(40, 40, 43), Color32::from_rgb(20, 20, 22));
        c.image(IMG_BRUSHED, plate, Rect::from_xyxy(0.0, 0.0, 1.4, 0.5), Color32::from_white_alpha(10));
        c.line_segment([plate.left_top() + vec2(0.0, 0.5), plate.right_top() + vec2(0.0, 0.5)], Stroke::new(1.0, Color32::from_white_alpha(60)));
        c.line_segment([plate.left_bottom() - vec2(0.0, 0.5), plate.right_bottom() - vec2(0.0, 0.5)], Stroke::new(1.0, Color32::from_black_alpha(200)));
        // A thin silver rule along the top.
        c.rect_filled(Rect::from_xyxy(48.0, 18.0, W - 48.0, 19.5), 0.0, Color32::from_rgb(120, 122, 126));

        // Name block.
        c.text(pos2(52.0, 46.0), Align2::LEFT_CENTER, "AMBIT", FontId::proportional(30.0), Color32::from_rgb(214, 214, 210));
        label(c, pos2(54.0, 70.0), Align2::LEFT_CENTER, "STEREO FIELD CONDITIONER", 7.5, INK_DIM);

        // Switches and the IN button.
        self.toggle(c, input, params, AUTO, pos2(70.0, 140.0), "LEVEL", "AUTO", "MANUAL");
        self.toggle(c, input, params, MONO_GUARD, pos2(124.0, 140.0), "MONO GUARD", "ON", "OFF");
        self.toggle(c, input, params, PROTECT, pos2(178.0, 140.0), "PROTECT", "ON", "OFF");
        let btn = Rect::from_center_size(pos2(232.0, 140.0), vec2(30.0, 22.0));
        if input.clicked(btn) {
            params.set(BYPASS, if bypass { 0.0 } else { 1.0 });
        }
        c.rect_filled(btn.translate(vec2(0.0, 2.0)), 3.0, Color32::from_black_alpha(160));
        c.rect_filled(btn.expand(2.0), 4.0, Color32::from_rgb(140, 142, 146));
        let lit = !bypass;
        if lit {
            c.rect_filled(btn.expand(8.0), 8.0, GREEN.gamma_multiply(0.12));
        }
        c.vgradient(btn, shade(GREEN, if lit { 0.95 } else { 0.25 }), shade(GREEN, if lit { 0.6 } else { 0.15 }));
        c.text(btn.center(), Align2::CENTER_CENTER, "IN", FontId::proportional(9.0), if lit { Color32::from_rgb(10, 40, 12) } else { INK_DIM });
        label(c, pos2(232.0, 174.0), Align2::CENTER_CENTER, "PROCESS", 8.0, INK);
        if input.hovered(btn) {
            c.cursor(Cursor::PointingHand);
        }

        // Meter, ladder and lamps.
        let mrect = Rect::from_xyxy(272.0, 30.0, 512.0, 118.0);
        self.meter(c, mrect, params.get(TARGET), auto);
        label(c, pos2(mrect.center().x, 132.0), Align2::CENTER_CENTER, "CONDITIONING", 7.5, INK_DIM);
        let segs = 14;
        let lit_n = (self.ladder / cutroom_dsp::ambit::SPACE_MAX as f32 * segs as f32).round() as usize;
        for k in 0..segs {
            let x0 = mrect.left() + 6.0 + k as f32 * ((mrect.width() - 12.0) / segs as f32);
            let r = Rect::from_xyxy(x0 + 1.0, 142.0, x0 + (mrect.width() - 12.0) / segs as f32 - 1.0, 150.0);
            let col = if k >= segs - 3 { AMBER } else { GREEN };
            let on = k < lit_n && !bypass;
            c.rect_filled(r.expand(1.0), 1.5, Color32::from_rgb(6, 6, 6));
            if on {
                c.rect_filled(r.expand(3.0), 3.0, col.gamma_multiply(0.15));
            }
            c.rect_filled(r, 1.0, shade(col, if on { 1.0 } else { 0.18 }));
        }
        let alarm = self.meters.alarm.load(Ordering::Relaxed);
        let clip = self.meters.clip.load(Ordering::Relaxed);
        let blink = if (input.time * 2.0).fract() < 0.5 { 1.0 } else { 0.35 };
        let w = self.warn.min(1.0);
        for (x, col, on, name) in [
            (282.0, AMBER, if auto { 1.0 } else { 0.0 }, "AUTO"),
            (338.0, RED, if bypass { 0.0 } else { w * w }, "PHASE"),
            (398.0, RED, if alarm { blink } else { 0.0 }, "ALARM"),
            (458.0, RED, if clip { 1.0 } else { 0.0 }, "CLIP"),
        ] {
            lamp(c, pos2(x, 176.0), 4.5, col, on);
            label(c, pos2(x + 10.0, 176.0), Align2::LEFT_CENTER, name, 7.0, INK_DIM);
        }
        if alarm || clip {
            c.repaint_after(1.0 / 8.0);
        }
        // RESET: a small black push-button that clears the latches.
        let rb = Rect::from_center_size(pos2(530.0, 176.0), vec2(22.0, 14.0));
        let pressed = input.held(rb);
        c.rect_filled(rb.expand(2.0), 3.0, Color32::from_rgb(120, 122, 126));
        c.vgradient(rb.translate(vec2(0.0, if pressed { 1.0 } else { 0.0 })), Color32::from_rgb(64, 64, 68), Color32::from_rgb(20, 20, 22));
        label(c, pos2(530.0, 194.0), Align2::CENTER_CENTER, "RESET", 6.5, INK_DIM);
        if input.clicked(rb) {
            self.meters.reset.store(true, Ordering::Relaxed);
            self.meters.alarm.store(false, Ordering::Relaxed);
            self.meters.clip.store(false, Ordering::Relaxed);
        }
        if input.hovered(rb) {
            c.cursor(Cursor::PointingHand);
            c.tooltip("Reset the alarm and clip lamps");
        }

        // Knobs.
        self.knob(c, input, params, SPACE, pos2(596.0, 86.0), 30.0, "SPACE", &["0", "", "", "", "", "", "150"]);
        self.knob(c, input, params, DIMENSION, pos2(696.0, 86.0), 30.0, "DISTANCE  FT", &["0", "", "10", "", "20", "", "30"]);
        self.knob(c, input, params, TARGET, pos2(776.0, 56.0), 13.0, "TARGET", &[]);
        self.knob(c, input, params, GATE, pos2(776.0, 138.0), 13.0, "MONO GATE", &[]);
        self.knob(c, input, params, RISE, pos2(838.0, 56.0), 13.0, "RISE", &[]);
        self.knob(c, input, params, FALL, pos2(838.0, 138.0), 13.0, "FALL", &[]);
        self.knob(c, input, params, OUTPUT, pos2(896.0, 97.0), 13.0, "OUTPUT", &[]);
        c.line_segment([pos2(740.0, 30.0), pos2(740.0, 180.0)], Stroke::new(1.0, Color32::from_black_alpha(140)));
        c.line_segment([pos2(741.0, 30.0), pos2(741.0, 180.0)], Stroke::new(1.0, Color32::from_white_alpha(18)));

        label(c, pos2(W - 48.0, H - 12.0), Align2::RIGHT_CENTER, "MODEL 70", 7.0, INK_DIM);
    }
}
