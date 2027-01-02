//! Descant's own panel: a 1950s table-top set in cream enamel with walnut
//! ends. Pick the key on a small octave at the left, set four voices on
//! cards in their own colours, and watch the lit keyboard along the bottom:
//! amber for the notes heard, each voice's colour for the notes it adds.
//! The pointer on that keyboard is the lowest note that gets a harmony.
//!
//! Parameters move only through [`Params`].

use std::f32::consts::PI;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::sync::Arc;

use af2_plugin::editor::*;
use descant_dsp::engine::Heard;
use descant_dsp::{Scale, VOICES};

use crate::id::*;
use crate::{interval, note_name, KEYS, SCALES, STEPS_MAX};

pub const W: f32 = 980.0;
pub const H: f32 = 408.0;

/// What the audio side shows the panel.
#[derive(Default)]
pub struct Shown {
    /// Notes heard, then each voice's notes: bit n is MIDI note n.
    notes: [[AtomicU64; 2]; VOICES + 1],
    /// The likely key plus one, 0 for none.
    key: AtomicU32,
}

impl Shown {
    pub fn store(&self, heard: Heard, key: Option<u32>) {
        for (to, m) in self.notes.iter().zip(std::iter::once(heard.input).chain(heard.voices)) {
            to[0].store(m as u64, Ordering::Relaxed);
            to[1].store((m >> 64) as u64, Ordering::Relaxed);
        }
        self.key.store(key.map_or(0, |k| k + 1), Ordering::Relaxed);
    }

    fn mask(&self, i: usize) -> u128 {
        let n = &self.notes[i];
        n[0].load(Ordering::Relaxed) as u128 | (n[1].load(Ordering::Relaxed) as u128) << 64
    }
}

const fn rgb(r: u8, g: u8, b: u8) -> Color32 {
    Color32::from_rgb(r, g, b)
}

const CREAM: Color32 = rgb(236, 226, 200);
const INK: Color32 = rgb(52, 40, 30);
const INK_DIM: Color32 = rgb(122, 106, 84);
const TEAL: Color32 = rgb(38, 104, 104);
const AMBER: Color32 = rgb(255, 176, 72);
const DARK: Color32 = rgb(30, 26, 24);
const VOICE_COLOURS: [Color32; VOICES] = [rgb(214, 74, 52), rgb(38, 138, 132), rgb(118, 150, 46), rgb(110, 92, 168)];

const IMG_WOOD: u32 = 1;
const START: f32 = PI * 0.75;
const SWEEP: f32 = PI * 1.5;
/// The lit keyboard covers a whole piano.
const KEY_LOW: i32 = 21;
const KEY_HIGH: i32 = 108;

fn shade(c: Color32, k: f32) -> Color32 {
    let f = |v: u8| (v as f32 * k).clamp(0.0, 255.0) as u8;
    rgb(f(c.r()), f(c.g()), f(c.b()))
}

fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let f = |a: u8, b: u8| (a as f32 + (b as f32 - a as f32) * t) as u8;
    rgb(f(a.r(), b.r()), f(a.g(), b.g()), f(a.b(), b.b()))
}

fn hash(x: u32, y: u32) -> f32 {
    let mut h = x.wrapping_mul(374_761_393) ^ y.wrapping_mul(668_265_263);
    h = (h ^ (h >> 13)).wrapping_mul(1_274_126_177);
    ((h ^ (h >> 16)) & 0xffff) as f32 / 65535.0
}

/// Walnut with the grain running up and down.
fn walnut(w: u32, h: u32) -> Vec<u8> {
    let mut v = Vec::with_capacity((w * h * 4) as usize);
    for y in 0..h {
        for x in 0..w {
            let bend = 3.0 * (y as f32 * 0.013).sin() + 1.5 * (y as f32 * 0.037 + 1.0).sin();
            let g = ((x as f32 + bend) * 0.9).sin() * 0.5 + ((x as f32 + bend * 1.7) * 2.3).sin() * 0.3;
            let pore = if hash(x, y / 9) > 0.93 { -0.5 } else { 0.0 };
            let l = 0.82 + 0.16 * g + 0.3 * pore + 0.06 * (hash(x, y) - 0.5);
            v.extend_from_slice(&[(112.0 * l) as u8, (68.0 * l) as u8, (38.0 * l) as u8, 255]);
        }
    }
    v
}

fn text(c: &mut Canvas, x: f32, y: f32, align: Align2, s: &str, size: f32, color: Color32) {
    c.text(pos2(x, y), align, s, FontId::proportional(size), color);
}

fn is_black(n: i32) -> bool {
    matches!(n.rem_euclid(12), 1 | 3 | 6 | 8 | 10)
}

/// White keys below `n`, counted from the first C.
fn whites_below(n: i32) -> i32 {
    [0, 1, 1, 2, 2, 3, 4, 4, 5, 5, 6, 6][n.rem_euclid(12) as usize] + 7 * n.div_euclid(12)
}

/// The key rectangles of a keyboard from `low` to `high` (both white).
fn key_rect(area: Rect, low: i32, high: i32, n: i32) -> Rect {
    let base = whites_below(low);
    let w = area.width() / (whites_below(high) - base + 1) as f32;
    let x = area.left() + (whites_below(n) - base) as f32 * w;
    if is_black(n) {
        Rect::from_xyxy(x - w * 0.31, area.top(), x + w * 0.31, area.top() + area.height() * 0.62)
    } else {
        Rect::from_xyxy(x, area.top(), x + w, area.bottom())
    }
}

fn key_at(area: Rect, low: i32, high: i32, p: Pos2) -> Option<i32> {
    let hit = |black: bool| (low..=high).find(|&n| is_black(n) == black && key_rect(area, low, high, n).contains(p));
    hit(true).or_else(|| hit(false))
}

pub struct Face {
    shown: Arc<Shown>,
    /// How bright each key glows: notes heard, then the voices.
    glow: [[f32; 128]; VOICES + 1],
    last_time: f64,
}

impl Face {
    pub fn new(shown: Arc<Shown>) -> Face {
        Face { shown, glow: [[0.0; 128]; VOICES + 1], last_time: 0.0 }
    }

    /// A black bakelite knob with a cream pointer.
    #[allow(clippy::too_many_arguments)]
    fn knob(&self, c: &mut Canvas, input: &Input, params: &mut Params<'_>, id: u32, center: Pos2, r: f32, name: &str, ring: Color32) {
        let hit = Rect::from_center_size(center, vec2(r * 2.5, r * 2.5));
        let active = controls::knob(input, params, id, hit, 0.005);
        let hover = input.hovered(hit);
        let n = params.normalized(id);
        let (a0, a1) = (START, START + SWEEP);
        c.arc(center, r + 4.0, a0, a1, Stroke::new(2.2, mix(CREAM, INK, 0.22)));
        // Pan, tone and detune grow from the middle.
        let from = match params.param(id) {
            Some(p) if p.min == -p.max => START + SWEEP * 0.5,
            _ => START,
        };
        let to = START + SWEEP * n;
        if (to - from).abs() > 0.02 {
            c.arc(center, r + 4.0, from.min(to), from.max(to), Stroke::new(2.2, ring));
        }
        c.circle_filled(center + vec2(0.0, 2.5), r + 0.5, Color32::from_black_alpha(70));
        c.circle_filled(center, r, rgb(26, 22, 21));
        for k in 0..18 {
            let d = Vec2::angled(k as f32 / 18.0 * PI * 2.0 + to);
            c.line_segment([center + d * (r * 0.86), center + d * (r - 0.3)], Stroke::new(1.2, rgb(58, 52, 49)));
        }
        c.circle_filled(center, r * 0.76, rgb(48, 42, 40));
        c.circle_filled(center - vec2(r * 0.2, r * 0.25), r * 0.4, Color32::from_white_alpha(22));
        let d = Vec2::angled(to);
        c.line_segment([center + d * (r * 0.25), center + d * (r * 0.9)], Stroke::new(2.0, CREAM));
        let value = params.text(id);
        let shown: &str = if active || hover { &value } else { name };
        text(c, center.x, center.y + r + 11.0, Align2::CENTER_CENTER, shown, 8.5, if active || hover { shade(ring, 0.8) } else { INK });
        if hover {
            c.cursor(if active { Cursor::Grabbing } else { Cursor::Grab });
        }
    }

    /// Two or more choices side by side; the chosen one is filled.
    #[allow(clippy::too_many_arguments)]
    fn choices(&self, c: &mut Canvas, input: &Input, params: &mut Params<'_>, id: u32, rect: Rect, names: &[&str], tips: &[&str]) {
        let w = rect.width() / names.len() as f32;
        let now = params.get(id).round() as usize;
        c.rect_filled(rect.expand(1.5), 4.0, mix(CREAM, INK, 0.45));
        for (i, name) in names.iter().enumerate() {
            let r = Rect::from_xyxy(rect.left() + i as f32 * w, rect.top(), rect.left() + (i + 1) as f32 * w, rect.bottom()).shrink(0.5);
            controls::choose(input, params, id, r, i as f32);
            c.rect_filled(r, 3.0, if now == i { TEAL } else { shade(CREAM, 1.04) });
            text(c, r.center().x, r.center().y, Align2::CENTER_CENTER, name, 8.5, if now == i { shade(CREAM, 1.06) } else { INK });
            if input.hovered(r) {
                c.cursor(Cursor::PointingHand);
                if let Some(t) = tips.get(i) {
                    c.tooltip(t);
                }
            }
        }
    }

    fn key_picker(&self, c: &mut Canvas, input: &Input, params: &mut Params<'_>) {
        let fixed = Scale::from_index(params.get(SCALE).round() as usize).is_fixed();
        text(c, 40.0, 76.0, Align2::LEFT_CENTER, "KEY", 9.5, INK);
        let area = Rect::from_xyxy(40.0, 88.0, 222.0, 156.0);
        let key = params.get(KEY).round() as i32;
        let scale = params.get(SCALE).round() as usize;
        let now = if fixed { "any key".to_string() } else { format!("{} {}", KEYS[key.clamp(0, 11) as usize], SCALES[scale.min(6)].to_lowercase()) };
        text(c, 222.0, 76.0, Align2::RIGHT_CENTER, &now, 11.0, TEAL);
        c.rect_filled(area.expand(3.0), 3.0, DARK);
        let hover = input.pointer.filter(|_| input.hovered(area)).and_then(|p| key_at(area, 0, 11, p));
        for black in [false, true] {
            for n in (0..12).filter(|n| is_black(*n) == black) {
                let r = key_rect(area, 0, 11, n);
                let mut col = if black { rgb(40, 34, 32) } else { rgb(250, 244, 226) };
                if hover == Some(n) {
                    col = mix(col, TEAL, 0.25);
                }
                if n == key && !fixed {
                    col = TEAL;
                }
                if fixed {
                    col = mix(col, CREAM, 0.5);
                }
                c.rect_filled(if black { r } else { r.shrink(0.6) }, 2.0, col);
                let ink = if n == key && !fixed { CREAM } else if black { rgb(190, 180, 160) } else { INK_DIM };
                text(c, r.center().x, r.bottom() - 8.0, Align2::CENTER_CENTER, KEYS[n as usize], if black { 7.5 } else { 9.0 }, ink);
            }
        }
        if let Some(n) = hover {
            c.cursor(Cursor::PointingHand);
            if input.pressed {
                params.set(KEY, n as f32);
            }
        }
        // The scale, in two rows.
        for (i, name) in ["Major", "Minor", "Harm.", "Dorian", "Mixolyd.", "Fixed maj", "Fixed min"].iter().enumerate() {
            let (row, col, of) = if i < 4 { (0, i, 4) } else { (1, i - 4, 3) };
            let w = 182.0 / of as f32;
            let r = Rect::from_min_size(pos2(40.0 + col as f32 * w, 166.0 + row as f32 * 21.0), vec2(w - 3.0, 18.0));
            controls::choose(input, params, SCALE, r, i as f32);
            let on = params.get(SCALE).round() as usize == i;
            c.rect_filled(r.expand(1.0), 4.0, mix(CREAM, INK, 0.45));
            c.rect_filled(r, 3.0, if on { TEAL } else { shade(CREAM, 1.04) });
            text(c, r.center().x, r.center().y, Align2::CENTER_CENTER, name, 8.0, if on { shade(CREAM, 1.06) } else { INK });
            if input.hovered(r) {
                c.cursor(Cursor::PointingHand);
                c.tooltip(match i {
                    5 => "No key: every note moves by the same major or perfect interval",
                    6 => "No key: every note moves by the same minor or perfect interval",
                    _ => SCALES[i],
                });
            }
        }
        // What the music seems to be in.
        let heard = self.shown.key.load(Ordering::Relaxed);
        let bar = Rect::from_xyxy(40.0, 213.0, 222.0, 235.0);
        c.rect_filled(bar, 4.0, DARK);
        if heard == 0 {
            text(c, 50.0, 224.0, Align2::LEFT_CENTER, "Listening for the key", 8.5, rgb(150, 130, 100));
        } else {
            let k = heard - 1;
            let name = format!("Sounds like {} {}", KEYS[k as usize % 12], if k < 12 { "major" } else { "minor" });
            text(c, 50.0, 224.0, Align2::LEFT_CENTER, &name, 9.0, AMBER);
            let b = Rect::from_xyxy(184.0, 216.0, 219.0, 232.0);
            c.rect_filled(b, 3.0, if input.hovered(b) { AMBER } else { shade(AMBER, 0.8) });
            text(c, b.center().x, b.center().y, Align2::CENTER_CENTER, "USE", 8.5, DARK);
            if input.hovered(b) {
                c.cursor(Cursor::PointingHand);
                c.tooltip("Set the key and scale to this");
            }
            if input.clicked(b) {
                params.set(KEY, (k % 12) as f32);
                params.set(SCALE, if k < 12 { 0.0 } else { 1.0 });
            }
        }
    }

    fn voice_card(&self, c: &mut Canvas, input: &Input, params: &mut Params<'_>, v: usize, card: Rect) {
        let colour = VOICE_COLOURS[v];
        let on = params.get(voice(v, ON)) >= 0.5;
        c.rect_filled(card.translate(vec2(0.0, 2.0)), 6.0, Color32::from_black_alpha(40));
        c.rect_filled(card, 6.0, shade(CREAM, 1.05));
        c.rect_stroke(card, 6.0, Stroke::new(1.0, mix(CREAM, INK, 0.3)));
        // The coloured head switches the voice.
        let head = Rect::from_xyxy(card.left() + 1.0, card.top() + 1.0, card.right() - 1.0, card.top() + 23.0);
        controls::toggle(input, params, voice(v, ON), head);
        c.rect_filled(head, 5.0, if on { colour } else { mix(CREAM, INK, 0.28) });
        let lamp = pos2(head.left() + 13.0, head.center().y);
        c.circle_filled(lamp, 5.0, Color32::from_black_alpha(110));
        c.circle_filled(lamp, 3.6, if on { rgb(255, 240, 190) } else { rgb(90, 78, 66) });
        text(c, head.left() + 25.0, head.center().y, Align2::LEFT_CENTER, &format!("VOICE {}", v + 1), 9.5, rgb(255, 250, 236));
        text(c, head.right() - 9.0, head.center().y, Align2::RIGHT_CENTER, if on { "ON" } else { "OFF" }, 8.0, rgb(255, 250, 236));
        if input.hovered(head) {
            c.cursor(Cursor::PointingHand);
        }
        // The interval window, with a step button at each end.
        let id = voice(v, STEPS);
        let win = Rect::from_xyxy(card.left() + 9.0, card.top() + 32.0, card.right() - 9.0, card.top() + 64.0);
        let steps = params.get(id).round() as i32;
        c.rect_filled(win, 4.0, DARK);
        let middle = Rect::from_xyxy(win.left() + 20.0, win.top(), win.right() - 20.0, win.bottom());
        controls::knob(input, params, id, middle, 0.006);
        text(c, win.center().x, win.center().y, Align2::CENTER_CENTER, &interval(steps), if steps.abs() == 7 { 10.5 } else { 13.0 }, if on { AMBER } else { rgb(150, 122, 82) });
        if input.hovered(middle) {
            c.cursor(Cursor::ResizeVertical);
        }
        for (x, by) in [(win.left(), -1), (win.right() - 20.0, 1)] {
            let b = Rect::from_xyxy(x, win.top(), x + 20.0, win.bottom());
            let m = b.center() + vec2(by as f32 * 2.5, 0.0);
            let d = by as f32 * 3.5;
            let hover = input.hovered(b);
            c.convex_polygon(&[pos2(m.x - d, m.y - 5.0), pos2(m.x + d, m.y), pos2(m.x - d, m.y + 5.0)], if hover { AMBER } else { rgb(180, 150, 104) }, Stroke::new(0.0, Color32::TRANSPARENT));
            if hover {
                c.cursor(Cursor::PointingHand);
            }
            if input.clicked(b) {
                params.set(id, (steps + by).clamp(-STEPS_MAX, STEPS_MAX) as f32);
            }
        }
        let ring = if on { colour } else { mix(CREAM, INK, 0.5) };
        let (x0, x1) = (card.left() + card.width() * 0.28, card.left() + card.width() * 0.72);
        self.knob(c, input, params, voice(v, LEVEL), pos2(x0, card.top() + 86.0), 12.0, "Level", ring);
        self.knob(c, input, params, voice(v, PAN), pos2(x1, card.top() + 86.0), 12.0, "Pan", ring);
        self.knob(c, input, params, voice(v, DETUNE), pos2(x0, card.top() + 133.0), 12.0, "Detune", ring);
        self.knob(c, input, params, voice(v, DELAY), pos2(x1, card.top() + 133.0), 12.0, "Delay", ring);
    }

    fn keyboard(&mut self, c: &mut Canvas, input: &Input, params: &mut Params<'_>, dt: f32) {
        let area = Rect::from_xyxy(40.0, 302.0, W - 40.0, 380.0);
        let case = Rect::from_xyxy(34.0, 256.0, W - 34.0, 387.0);
        c.rect_filled(case, 6.0, DARK);
        let mut lit = false;
        for i in 0..=VOICES {
            let mask = self.shown.mask(i);
            for (n, g) in self.glow[i].iter_mut().enumerate() {
                let on = mask >> n & 1 == 1;
                *g += ((on as u8 as f32) - *g) * (1.0 - (-dt / if on { 0.02 } else { 0.12 }).exp());
                lit |= *g > 0.02;
            }
        }
        if lit {
            c.repaint_after(1.0 / 30.0);
        }
        let low = params.get(LOWEST).round() as i32;
        for black in [false, true] {
            for n in (KEY_LOW..=KEY_HIGH).filter(|n| is_black(*n) == black) {
                let r = key_rect(area, KEY_LOW, KEY_HIGH, n);
                let mut col = if black { rgb(44, 38, 36) } else { rgb(246, 240, 222) };
                if n < low {
                    col = mix(col, DARK, 0.45);
                }
                let r = if black { r } else { r.shrink(0.5) };
                c.rect_filled(r, 1.5, col);
                // Stack a bar of each colour that sounds here.
                let mut y = r.bottom() - 2.0;
                let h = if black { 6.5 } else { 4.6 };
                for i in 0..=VOICES {
                    let g = self.glow[i][n as usize];
                    if g > 0.03 {
                        let colour = if i == 0 { AMBER } else { VOICE_COLOURS[i - 1] };
                        let bar = Rect::from_xyxy(r.left() + 1.0, y - h, r.right() - 1.0, y);
                        c.rect_filled(bar, 1.5, colour.gamma_multiply(g.min(1.0)));
                        y -= h + 1.0;
                    }
                }
            }
        }
        for n in (24..=KEY_HIGH).step_by(12) {
            let r = key_rect(area, KEY_LOW, KEY_HIGH, n);
            text(c, r.center().x, area.top() - 8.0, Align2::CENTER_CENTER, &note_name(n), 7.0, rgb(150, 132, 104));
        }
        // The lowest note: a pointer that slides along the top.
        let track = Rect::from_xyxy(area.left() - 6.0, 260.0, area.right() + 6.0, 300.0);
        let x = key_rect(area, KEY_LOW, KEY_HIGH, low).left();
        let grab = input.held(track);
        if input.double_clicked_in(track) {
            params.reset(LOWEST);
        } else {
            if input.pressed_in(track) {
                params.begin_edit(LOWEST);
            }
            if grab {
                if let Some(p) = input.pointer {
                    let nearest = (KEY_LOW..=84).min_by(|a, b| {
                        let d = |n: i32| (key_rect(area, KEY_LOW, KEY_HIGH, n).left() - p.x).abs();
                        d(*a).total_cmp(&d(*b))
                    });
                    params.set(LOWEST, nearest.unwrap_or(48) as f32);
                }
            }
            if input.released_from(track) {
                params.end_edit(LOWEST);
            }
        }
        let hot = grab || input.hovered(track);
        let col = if hot { AMBER } else { rgb(214, 196, 158) };
        c.line_segment([pos2(x, 274.0), pos2(x, area.bottom())], Stroke::new(1.4, col));
        c.convex_polygon(&[pos2(x - 6.0, 268.0), pos2(x + 6.0, 268.0), pos2(x, 278.0)], col, Stroke::new(0.0, Color32::TRANSPARENT));
        let label = format!("Harmony from {} up", note_name(low));
        let (lx, al) = if low > 72 { (x - 11.0, Align2::RIGHT_CENTER) } else { (x + 11.0, Align2::LEFT_CENTER) };
        text(c, lx, 271.0, al, &label, 9.0, col);
        if hot {
            c.cursor(Cursor::ResizeHorizontal);
        }
        // The legend, on the side the pointer leaves free.
        let mut lx = if low > 62 { 52.0 } else { W - 318.0 };
        for (i, name) in ["Heard", "Voice 1", "Voice 2", "Voice 3", "Voice 4"].iter().enumerate() {
            c.circle_filled(pos2(lx, 271.0), 3.5, if i == 0 { AMBER } else { VOICE_COLOURS[i - 1] });
            text(c, lx + 7.0, 271.0, Align2::LEFT_CENTER, name, 8.0, rgb(190, 174, 144));
            lx += 55.0;
        }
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
        if !c.has_image(IMG_WOOD) {
            c.upload_image(IMG_WOOD, 48, 512, &walnut(48, 512));
        }
        let dt = if self.last_time > 0.0 { (input.time - self.last_time).clamp(0.0, 0.25) as f32 } else { 0.0 };
        self.last_time = input.time;
        // Sound may start at any time, so look again now and then.
        c.repaint_after(1.0 / 15.0);

        // Walnut ends and the enamel front.
        for x in [0.0, W - 24.0] {
            let end = Rect::from_xyxy(x, 0.0, x + 24.0, H);
            c.image(IMG_WOOD, end, Rect::from_xyxy(0.0, 0.0, 0.5, 1.0), Color32::WHITE);
            let (a, b) = if x == 0.0 { (0, 110) } else { (110, 0) };
            c.hgradient(end, Color32::from_black_alpha(a), Color32::from_black_alpha(b));
        }
        let front = Rect::from_xyxy(24.0, 0.0, W - 24.0, H);
        c.vgradient(front, shade(CREAM, 1.03), shade(CREAM, 0.93));
        let band = Rect::from_xyxy(24.0, 0.0, W - 24.0, 52.0);
        c.vgradient(band, shade(TEAL, 1.12), shade(TEAL, 0.9));
        c.rect_filled(Rect::from_xyxy(24.0, 52.0, W - 24.0, 54.0), 0.0, rgb(196, 168, 104));
        text(c, 42.0, 26.0, Align2::LEFT_CENTER, "Descant", 27.0, shade(CREAM, 1.05));
        text(c, 158.0, 31.0, Align2::LEFT_CENTER, "harmony for chords and melodies", 10.0, mix(CREAM, TEAL, 0.25));

        self.key_picker(c, input, params);
        for v in 0..VOICES {
            let x = 242.0 + v as f32 * 122.0;
            self.voice_card(c, input, params, v, Rect::from_xyxy(x, 70.0, x + 114.0, 237.0));
        }

        // What to harmonise, and how fast.
        self.choices(
            c,
            input,
            params,
            FOLLOW,
            Rect::from_xyxy(742.0, 76.0, 938.0, 94.0),
            &["All notes", "Melody only"],
            &["Every note of a chord gets its harmony", "Only the highest note gets a harmony"],
        );
        for (id, x, name) in [(BODY, 766.0, "Body"), (TONE, 840.0, "Tone"), (DRIFT, 914.0, "Drift")] {
            self.knob(c, input, params, id, pos2(x, 123.0), 14.0, name, TEAL);
        }
        for (id, x, name) in [(DRY, 766.0, "Original"), (HARMONY, 840.0, "Harmony"), (OUTPUT, 914.0, "Output")] {
            self.knob(c, input, params, id, pos2(x, 178.0), 17.0, name, VOICE_COLOURS[0]);
        }
        self.choices(
            c,
            input,
            params,
            SPEED,
            Rect::from_xyxy(742.0, 217.0, 938.0, 235.0),
            &["Studio", "Live"],
            &["Clearest chords, longer delay", "Half the delay, for playing live; low chords are less clear"],
        );

        // The mains switch: lit while Descant is in.
        let bypass = params.get(BYPASS) >= 0.5;
        let sw = Rect::from_xyxy(W - 92.0, 15.0, W - 42.0, 38.0);
        controls::toggle(input, params, BYPASS, sw);
        c.rect_filled(sw.expand(2.0), 5.0, shade(TEAL, 0.55));
        c.rect_filled(sw, 4.0, if bypass { rgb(74, 62, 50) } else { AMBER });
        text(c, sw.center().x, sw.center().y, Align2::CENTER_CENTER, if bypass { "OFF" } else { "ON" }, 10.5, if bypass { rgb(176, 160, 132) } else { DARK });
        if input.hovered(sw) {
            c.cursor(Cursor::PointingHand);
            c.tooltip("Switch the whole plug-in off and on");
        }

        self.keyboard(c, input, params, dt);
    }
}
