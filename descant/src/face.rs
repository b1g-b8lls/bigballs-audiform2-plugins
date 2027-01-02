//! Descant's own panel: a small recording piano. Whatever it hears is punched
//! into the paper roll above the keys, and every harmony note with it, lit in
//! its voice's colour, so the roll shows what each voice just sang. The keys
//! go down with the notes.
//!
//! The rest are things such a piano could have had: an enamel key dial laid
//! out in fifths, with a jewel that lights beside the key it hears; an organ
//! stop for each voice, pulled out when the voice sings, next to a drum that
//! rolls from interval to interval; and three pedals for the switches. The
//! brass slide on the rail sets the lowest note that gets a harmony.
//!
//! Parameters move only through [`Params`].

use std::collections::VecDeque;
use std::f32::consts::PI;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::sync::Arc;

use af2_plugin::editor::*;
use descant_dsp::engine::Heard;
use descant_dsp::{Scale, VOICES};

use crate::id::*;
use crate::{interval, note_name, KEYS, STEPS_MAX};

pub const W: f32 = 980.0;
pub const H: f32 = 560.0;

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

const IVORY: Color32 = rgb(246, 238, 214);
const INK: Color32 = rgb(44, 30, 20);
const GOLD: Color32 = rgb(226, 186, 104);
const BRASS: Color32 = rgb(204, 164, 86);
const AMBER: Color32 = rgb(255, 176, 72);
const DARK: Color32 = rgb(22, 15, 11);
const VOICE_COLOURS: [Color32; VOICES] = [rgb(226, 74, 52), rgb(36, 158, 150), rgb(128, 166, 48), rgb(134, 106, 206)];
const CLEAR: Stroke = Stroke { width: 0.0, color: Color32::TRANSPARENT };

const IMG_WOOD: u32 = 1;
const IMG_BRASS: u32 = 2;
const IMG_PAPER: u32 = 3;

const START: f32 = PI * 0.75;
const SWEEP: f32 = PI * 1.5;
/// The keyboard is a whole piano's.
const KEY_LOW: i32 = 21;
const KEY_HIGH: i32 = 108;
/// The key dial runs in fifths from C at the top.
const FIFTHS: [i32; 12] = [0, 7, 2, 9, 4, 11, 6, 1, 8, 3, 10, 5];
/// How far the paper moves in a second.
const PAPER_SPEED: f32 = 26.0;
/// A note that drops out for less than this much paper is one note.
const PAPER_GAP: f32 = 3.5;
/// The paper runs on this long after the last note, then stops.
const RUN_ON: f64 = 1.2;

fn shade(c: Color32, k: f32) -> Color32 {
    let f = |v: u8| (v as f32 * k).clamp(0.0, 255.0) as u8;
    rgb(f(c.r()), f(c.g()), f(c.b()))
}

fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let f = |a: u8, b: u8| (a as f32 + (b as f32 - a as f32) * t) as u8;
    rgb(f(a.r(), b.r()), f(a.g(), b.g()), f(a.b(), b.b()))
}

fn black(a: u8) -> Color32 {
    Color32::from_black_alpha(a)
}

/// A light veil. The SDK's `from_white_alpha` is much brighter when faint.
fn white(a: u8) -> Color32 {
    Color32::from_rgba_premultiplied(a, a, a, a)
}

fn hash(x: u32, y: u32) -> f32 {
    let mut h = x.wrapping_mul(374_761_393) ^ y.wrapping_mul(668_265_263);
    h = (h ^ (h >> 13)).wrapping_mul(1_274_126_177);
    ((h ^ (h >> 16)) & 0xffff) as f32 / 65535.0
}

/// Smooth noise that repeats every `wrap` cells across.
fn noise(x: f32, y: f32, wrap: u32) -> f32 {
    let (x0, y0) = (x.floor(), y.floor());
    let ease = |t: f32| t * t * (3.0 - 2.0 * t);
    let (fx, fy) = (ease(x - x0), ease(y - y0));
    let at = |i: u32, j: u32| hash((x0 as u32 + i) % wrap, y0 as u32 + j);
    let row = |j: u32| at(0, j) + (at(1, j) - at(0, j)) * fx;
    row(0) + (row(1) - row(0)) * fy
}

const WOOD: (u32, u32) = (512, 256);

/// Polished walnut with the grain running across.
fn walnut() -> Vec<u8> {
    let (w, h) = WOOD;
    let mut v = Vec::with_capacity((w * h * 4) as usize);
    for y in 0..h {
        for x in 0..w {
            let (fx, fy) = (x as f32 / w as f32, y as f32);
            let bend = 26.0 * noise(fx * 4.0, fy / 70.0, 4) + 6.0 * noise(fx * 12.0, fy / 22.0 + 40.0, 12);
            let ring = ((fy + bend) * 0.42).sin() * 0.5 + 0.5;
            let fine = noise(fx * 24.0, (fy + bend) * 1.3, 24);
            let pore = if hash(x / 14, y.wrapping_add(900)) > 0.955 { 0.16 } else { 0.0 };
            let l = 0.74 + 0.15 * ring * ring + 0.16 * fine - pore;
            v.extend_from_slice(&[(122.0 * l) as u8, (68.0 * l) as u8, (36.0 * l) as u8, 255]);
        }
    }
    v
}

/// Brushed brass, light grey so that each use can tint it.
fn brushed() -> Vec<u8> {
    let mut v = Vec::with_capacity(128 * 128 * 4);
    for y in 0..128 {
        for x in 0..128 {
            let l = (216.0 + 18.0 * noise(x as f32 / 32.0, y as f32 * 7.0, 4) + 16.0 * hash(3, y) - 5.0 * hash(x, y)) as u8;
            v.extend_from_slice(&[l, l, l, 255]);
        }
    }
    v
}

/// Old roll paper, a little blotchy and flecked.
fn paper() -> Vec<u8> {
    let mut v = Vec::with_capacity(128 * 128 * 4);
    for y in 0..128u32 {
        for x in 0..128u32 {
            let blot = noise(x as f32 / 16.0, y as f32 / 16.0, 8);
            let fleck = if hash(x, y) > 0.992 { 0.06 } else { 0.0 };
            let l = 0.955 + 0.045 * blot - fleck - 0.015 * hash(y, x);
            v.extend_from_slice(&[(240.0 * l) as u8, (222.0 * l) as u8, (180.0 * l) as u8, 255]);
        }
    }
    v
}

fn text(c: &mut Canvas, x: f32, y: f32, align: Align2, s: &str, size: f32, color: Color32) {
    c.text(pos2(x, y), align, s, FontId::proportional(size), color);
}

/// Letters cut into brass: dark, with light caught on the lower edge.
fn engraved(c: &mut Canvas, x: f32, y: f32, align: Align2, s: &str, size: f32) {
    text(c, x, y + 0.7, align, s, size, white(90));
    text(c, x, y, align, s, size, rgb(58, 38, 14));
}

/// Gold leaf on dark wood.
fn gilt(c: &mut Canvas, x: f32, y: f32, align: Align2, s: &str, size: f32) {
    text(c, x + 0.6, y + 1.0, align, s, size, black(170));
    text(c, x, y, align, s, size, GOLD);
}

fn is_black(n: i32) -> bool {
    matches!(n.rem_euclid(12), 1 | 3 | 6 | 8 | 10)
}

/// White keys below `n`, counted from the lowest C.
fn whites_below(n: i32) -> i32 {
    [0, 1, 1, 2, 2, 3, 4, 4, 5, 5, 6, 6][n.rem_euclid(12) as usize] + 7 * n.div_euclid(12)
}

fn keys_area() -> Rect {
    Rect::from_xyxy(40.0, 404.0, W - 40.0, 484.0)
}

fn roll_area() -> Rect {
    Rect::from_xyxy(36.0, 226.0, W - 36.0, 350.0)
}

fn key_rect(n: i32) -> Rect {
    let area = keys_area();
    let base = whites_below(KEY_LOW);
    let w = area.width() / (whites_below(KEY_HIGH) - base + 1) as f32;
    let x = area.left() + (whites_below(n) - base) as f32 * w;
    if is_black(n) {
        Rect::from_xyxy(x - w * 0.3, area.top(), x + w * 0.3, area.top() + 50.0)
    } else {
        Rect::from_xyxy(x, area.top(), x + w, area.bottom())
    }
}

fn wood(c: &mut Canvas, r: Rect, seed: f32, tint: u8) {
    let uv = Rect::from_min_size(pos2(seed, seed * 0.7), vec2(r.width() / WOOD.0 as f32, r.height() / WOOD.1 as f32));
    c.image(IMG_WOOD, r, uv, Color32::from_gray(tint));
}

/// A brass plate with a bevel and a slow sheen.
fn plate(c: &mut Canvas, r: Rect) {
    c.rect_filled(r.translate(vec2(0.0, 2.5)).expand(1.0), 4.0, black(130));
    c.image(IMG_BRASS, r, Rect::from_xyxy(0.0, 0.0, r.width() / 128.0, r.height() / 128.0), BRASS);
    c.gradient(r, true, &[(0.0, white(0)), (0.3, white(54)), (0.5, white(8)), (0.8, black(34)), (1.0, black(8))]);
    c.line(&[r.left_bottom(), r.left_top(), r.right_top()], Stroke::new(1.2, rgb(250, 226, 166)));
    c.line(&[r.right_top(), r.right_bottom(), r.left_bottom()], Stroke::new(1.2, rgb(112, 80, 32)));
}

fn screw(c: &mut Canvas, p: Pos2, turn: f32) {
    c.circle_filled(p + vec2(0.0, 0.8), 3.1, black(110));
    c.circle_filled(p, 2.8, rgb(226, 190, 112));
    c.circle_filled(p - vec2(0.6, 0.7), 1.5, white(70));
    let d = Vec2::angled(turn) * 2.3;
    c.line_segment([p - d, p + d], Stroke::new(1.0, rgb(84, 58, 22)));
}

/// A stretch of one note on the paper, in units of paper.
struct Hole {
    lane: u8,
    note: u8,
    from: f32,
    to: f32,
}

pub struct Face {
    shown: Arc<Shown>,
    holes: VecDeque<Hole>,
    /// How much paper has passed.
    paper: f32,
    last_note: f64,
    /// How far each key is down, 0 to 1, and in what colour.
    down: [f32; 128],
    tint: [Color32; 128],
    /// The stops, the drums and the pedals glide to where they belong.
    stops: [f32; VOICES],
    drums: [f32; VOICES],
    pedals: [f32; 3],
    dial: f32,
    last_time: f64,
}

impl Face {
    pub fn new(shown: Arc<Shown>) -> Face {
        Face {
            shown,
            holes: VecDeque::with_capacity(1024),
            paper: 0.0,
            last_note: f64::MIN,
            down: [0.0; 128],
            tint: [AMBER; 128],
            stops: [f32::NAN; VOICES],
            drums: [f32::NAN; VOICES],
            pedals: [f32::NAN; 3],
            dial: f32::NAN,
            last_time: 0.0,
        }
    }

    /// Moves everything that moves by itself.
    fn animate(&mut self, c: &mut Canvas, time: f64, params: &Params<'_>) {
        let dt = if self.last_time > 0.0 { (time - self.last_time).clamp(0.0, 0.25) as f32 } else { 0.0 };
        self.last_time = time;
        let mut moving = false;
        let mut glide = |now: &mut f32, to: f32, seconds: f32| {
            if !now.is_finite() || (to - *now).abs() < 0.004 {
                *now = to;
            } else {
                *now += (to - *now) * (1.0 - (-dt / seconds).exp());
                moving = true;
            }
        };
        for v in 0..VOICES {
            glide(&mut self.stops[v], params.get(voice(v, ON)).round(), 0.05);
            glide(&mut self.drums[v], params.get(voice(v, STEPS)).round(), 0.06);
        }
        for (now, id) in self.pedals.iter_mut().zip([FOLLOW, SPEED, BYPASS]) {
            glide(now, params.get(id).round(), 0.05);
        }
        // The pointer takes the short way round.
        let slot = FIFTHS.iter().position(|k| *k == params.get(KEY).round() as i32).unwrap_or(0) as f32;
        let to = if self.dial.is_finite() { slot + 12.0 * ((self.dial - slot) / 12.0).round() } else { slot };
        glide(&mut self.dial, to, 0.09);

        let masks: [u128; VOICES + 1] = std::array::from_fn(|i| self.shown.mask(i));
        let all = masks.iter().fold(0, |a, b| a | b);
        if all != 0 {
            self.last_note = time;
        }
        for n in 0..128 {
            let on = all >> n & 1 == 1;
            if on {
                let lane = (0..=VOICES).find(|i| masks[*i] >> n & 1 == 1).unwrap_or(0);
                self.tint[n] = if lane == 0 { AMBER } else { VOICE_COLOURS[lane - 1] };
            }
            glide(&mut self.down[n], on as u8 as f32, if on { 0.02 } else { 0.07 });
        }
        if time - self.last_note < RUN_ON {
            moving = true;
            let from = self.paper;
            self.paper += dt * PAPER_SPEED;
            for (lane, mask) in masks.iter().enumerate() {
                for n in (KEY_LOW..=KEY_HIGH).filter(|n| mask >> n & 1 == 1) {
                    let same = |h: &&mut Hole| h.lane as usize == lane && h.note as i32 == n;
                    match self.holes.iter_mut().rev().take_while(|h| from - h.from < 400.0).find(same) {
                        Some(h) if from - h.to < PAPER_GAP => h.to = self.paper,
                        _ => self.holes.push_back(Hole { lane: lane as u8, note: n as u8, from, to: self.paper }),
                    }
                }
            }
            while self.holes.len() > 1000 || self.holes.front().is_some_and(|h| self.paper - h.to > 160.0 && self.paper - h.from > 160.0) {
                self.holes.pop_front();
            }
        }
        // Sound may start at any time, so look again now and then.
        c.repaint_after(if moving { 1.0 / 40.0 } else { 1.0 / 12.0 });
    }

    fn cabinet(&self, c: &mut Canvas) {
        wood(c, Rect::from_xyxy(0.0, 0.0, W, H), 0.0, 255);
        // The lid's rounded edge, and the polish below it.
        wood(c, Rect::from_xyxy(0.0, 0.0, W, 16.0), 0.31, 255);
        c.gradient(Rect::from_xyxy(0.0, 0.0, W, 16.0), false, &[(0.0, white(20)), (0.3, white(70)), (0.55, white(0)), (1.0, black(120))]);
        c.vgradient(Rect::from_xyxy(0.0, 16.0, W, 28.0), black(130), black(0));
        c.gradient(Rect::from_xyxy(0.0, 16.0, W, H), true, &[(0.0, black(120)), (0.05, black(0)), (0.32, white(16)), (0.6, black(0)), (0.95, black(0)), (1.0, black(120))]);
        // The cheeks on either side of the keys.
        for (x0, x1) in [(0.0, 32.0), (W - 32.0, W)] {
            let r = Rect::from_xyxy(x0, 214.0, x1, 496.0);
            wood(c, r, 0.53, 235);
            c.hgradient(r, white(26), black(90));
            c.rect_stroke(r, 2.0, Stroke::new(1.0, black(150)));
        }
    }

    /// Body, Tone and the rest: ebony with a mother-of-pearl dot.
    #[allow(clippy::too_many_arguments)]
    fn ebony_knob(&self, c: &mut Canvas, input: &Input, params: &mut Params<'_>, id: u32, center: Pos2, r: f32, name: &str) {
        let (to, value, hot) = self.turn(c, input, params, id, center, r);
        for k in 0..=10 {
            let d = Vec2::angled(START + SWEEP * k as f32 / 10.0);
            let long = if k % 5 == 0 { 6.5 } else { 4.5 };
            c.line_segment([center + d * (r + 2.5), center + d * (r + long)], Stroke::new(1.0, shade(GOLD, 0.85)));
        }
        c.circle_filled(center + vec2(1.0, 4.0), r + 1.0, black(120));
        c.circle_filled(center, r, rgb(12, 10, 10));
        c.circle_filled(center - vec2(0.0, 0.8), r - 1.0, rgb(44, 38, 37));
        c.circle_filled(center, r * 0.8, rgb(22, 19, 19));
        c.circle_filled(center - vec2(0.0, 1.0), r * 0.72, rgb(38, 33, 32));
        c.arc(center, r * 0.55, PI * 1.1, PI * 1.55, Stroke::new(2.2, white(56)));
        let dot = center + Vec2::angled(to) * (r * 0.6);
        c.circle_filled(dot, 2.9, rgb(206, 214, 214));
        c.circle_filled(dot - vec2(0.5, 0.6), 1.7, rgb(255, 246, 250));
        if hot {
            text(c, center.x, center.y + r + 12.0, Align2::CENTER_CENTER, &value, 10.0, AMBER);
        } else {
            gilt(c, center.x, center.y + r + 12.0, Align2::CENTER_CENTER, name, 10.0);
        }
    }

    /// A small turned brass knob for the voice plates.
    fn brass_knob(&self, c: &mut Canvas, input: &Input, params: &mut Params<'_>, id: u32, center: Pos2, name: &str) {
        let r = 10.5;
        let (to, value, hot) = self.turn(c, input, params, id, center, r);
        for k in [0, 5, 10] {
            let d = Vec2::angled(START + SWEEP * k as f32 / 10.0);
            c.line_segment([center + d * (r + 2.0), center + d * (r + 4.5)], Stroke::new(1.0, rgb(70, 46, 16)));
        }
        c.circle_filled(center + vec2(1.0, 3.0), r + 0.8, black(110));
        c.circle_filled(center, r, rgb(116, 82, 32));
        for k in 0..26 {
            let a = k as f32 / 26.0 * PI * 2.0 + to;
            let d = Vec2::angled(a);
            let light = 0.5 - 0.5 * (a - PI * 0.25).cos();
            c.line_segment([center + d * (r * 0.8), center + d * (r - 0.2)], Stroke::new(1.1, mix(rgb(126, 90, 36), rgb(255, 232, 166), light)));
        }
        c.circle_filled(center, r * 0.78, rgb(222, 182, 102));
        c.circle_filled(center - vec2(1.6, 2.0), r * 0.5, rgb(244, 214, 142));
        c.circle_filled(center - vec2(2.2, 2.8), r * 0.24, white(120));
        let d = Vec2::angled(to);
        c.line_segment([center + d * (r * 0.2), center + d * (r * 0.82)], Stroke::new(1.8, rgb(52, 32, 10)));
        engraved(c, center.x, center.y + r + 9.5, Align2::CENTER_CENTER, if hot { &value } else { name }, 9.0);
    }

    /// The hand on a knob: its angle, its value and whether it is in use.
    fn turn(&self, c: &mut Canvas, input: &Input, params: &mut Params<'_>, id: u32, center: Pos2, r: f32) -> (f32, String, bool) {
        let hit = Rect::from_center_size(center, vec2(r * 2.5, r * 2.5));
        let active = controls::knob(input, params, id, hit, 0.005);
        let hover = input.hovered(hit);
        if active || hover {
            c.cursor(if active { Cursor::Grabbing } else { Cursor::Grab });
        }
        (START + SWEEP * params.normalized(id), params.text(id), active || hover)
    }

    fn key_dial(&self, c: &mut Canvas, input: &Input, params: &mut Params<'_>) {
        let o = pos2(100.0, 104.0);
        let fixed = Scale::from_index(params.get(SCALE).round() as usize).is_fixed();
        let key = params.get(KEY).round() as i32;
        let heard = self.shown.key.load(Ordering::Relaxed);
        // A brass bezel around white enamel.
        c.circle_filled(o + vec2(1.0, 4.0), 70.0, black(140));
        c.circle_filled(o, 69.0, rgb(122, 88, 36));
        c.circle_filled(o - vec2(0.6, 1.0), 67.5, rgb(240, 208, 134));
        c.circle_filled(o, 65.0, rgb(150, 112, 50));
        c.circle_filled(o, 63.5, rgb(238, 232, 214));
        c.circle_filled(o - vec2(6.0, 9.0), 50.0, white(50));
        c.circle_stroke(o, 35.0, Stroke::new(0.8, rgb(150, 130, 100)));
        let at = |slot: f32| Vec2::angled(slot / 12.0 * PI * 2.0 - PI * 0.5);
        for (slot, k) in FIFTHS.iter().enumerate() {
            let d = at(slot as f32);
            let p = o + d * 44.5;
            let hit = Rect::from_center_size(o + d * 48.0, vec2(23.0, 23.0));
            let hover = input.hovered(hit);
            if input.clicked(hit) {
                params.set(KEY, *k as f32);
            }
            if hover {
                c.cursor(Cursor::PointingHand);
                c.circle_filled(p, 9.5, rgb(190, 140, 60).gamma_multiply(0.27));
            }
            let ink = if *k == key && !fixed { rgb(170, 32, 20) } else if fixed { rgb(168, 156, 134) } else { INK };
            text(c, p.x, p.y, Align2::CENTER_CENTER, KEYS[*k as usize], if *k == key && !fixed { 13.0 } else { 11.0 }, ink);
            // The jewel lights beside the key Descant hears.
            let j = o + d * 57.5;
            let lit = heard > 0 && (heard - 1) % 12 == *k as u32;
            c.circle_filled(j, 3.1, rgb(140, 104, 46));
            if lit {
                c.circle_filled(j, 8.0, rgb(255, 150, 30).gamma_multiply(0.27));
            }
            c.circle_filled(j, 2.3, if lit { rgb(255, 150, 30) } else { rgb(92, 50, 22) });
            c.circle_filled(j - vec2(0.6, 0.7), 0.8, white(if lit { 230 } else { 90 }));
        }
        // A blued steel hand.
        let d = at(self.dial);
        let side = vec2(-d.y, d.x);
        let hand = if fixed { rgb(150, 146, 140) } else { rgb(28, 40, 84) };
        for (off, col) in [(vec2(1.0, 2.5), black(60)), (vec2(0.0, 0.0), hand)] {
            let b = o + off;
            c.convex_polygon(&[b - d * 9.0 + side * 2.0, b + d * 20.0 + side * 3.6, b + d * 33.0, b + d * 20.0 - side * 3.6, b - d * 9.0 - side * 2.0], col, CLEAR);
        }
        c.circle_filled(o, 5.0, rgb(132, 96, 40));
        c.circle_filled(o - vec2(0.6, 0.8), 3.8, rgb(244, 212, 138));

        // The scales are ivory tablets that rock down when chosen.
        let chosen = params.get(SCALE).round() as usize;
        for (i, name) in ["Major", "Minor", "Harm. min", "Dorian", "Mixolyd.", "Fixed maj", "Fixed min"].iter().enumerate() {
            let r = Rect::from_min_size(pos2(178.0, 35.0 + i as f32 * 20.2), vec2(58.0, 17.5));
            controls::choose(input, params, SCALE, r, i as f32);
            let on = chosen == i;
            c.rect_filled(r.expand(1.5), 3.0, black(170));
            let r = if on { r.translate(vec2(0.0, 1.0)) } else { r };
            if on {
                c.vgradient(r, rgb(196, 176, 130), rgb(244, 226, 178));
                c.rect_filled(Rect::from_xyxy(r.left(), r.top(), r.left() + 4.0, r.bottom()), 0.0, rgb(184, 40, 26));
            } else {
                c.vgradient(r, rgb(255, 251, 236), rgb(222, 210, 180));
                c.line_segment([r.left_bottom() - vec2(0.0, 1.0), r.right_bottom() - vec2(0.0, 1.0)], Stroke::new(1.6, rgb(160, 146, 116)));
            }
            text(c, r.center().x + 1.5, r.center().y, Align2::CENTER_CENTER, name, 9.0, INK);
            if input.hovered(r) {
                c.cursor(Cursor::PointingHand);
                c.tooltip(match i {
                    2 => "Harmonic minor",
                    4 => "Mixolydian: major with a flat seventh",
                    5 => "No key: every note moves by the same major or perfect interval",
                    6 => "No key: every note moves by the same minor or perfect interval",
                    _ => name,
                });
            }
        }
        // What it hears, on a slip of paper to click.
        let slip = Rect::from_xyxy(40.0, 184.0, 236.0, 202.0);
        c.rect_filled(slip.translate(vec2(0.0, 1.5)), 1.5, black(120));
        c.image(IMG_PAPER, slip, Rect::from_xyxy(0.0, 0.0, 1.5, 0.15), Color32::WHITE);
        if heard == 0 {
            text(c, slip.center().x, slip.center().y, Align2::CENTER_CENTER, "Listening for the key", 9.5, rgb(112, 88, 60));
        } else {
            let k = heard - 1;
            let hover = input.hovered(slip);
            let name = format!("Sounds like {} {}: click to use", KEYS[k as usize % 12], if k < 12 { "major" } else { "minor" });
            text(c, slip.center().x, slip.center().y, Align2::CENTER_CENTER, &name, 9.5, if hover { rgb(176, 36, 22) } else { INK });
            if hover {
                c.cursor(Cursor::PointingHand);
            }
            if input.clicked(slip) {
                params.set(KEY, (k % 12) as f32);
                params.set(SCALE, if k < 12 { 0.0 } else { 1.0 });
            }
        }
    }

    fn voice_plate(&self, c: &mut Canvas, input: &Input, params: &mut Params<'_>, v: usize, r: Rect) {
        let colour = VOICE_COLOURS[v];
        plate(c, r);
        for (k, p) in [r.left_top() + vec2(6.0, 6.0), r.right_top() + vec2(-6.0, 6.0), r.left_bottom() + vec2(6.0, -6.0), r.right_bottom() + vec2(-6.0, -6.0)].into_iter().enumerate() {
            screw(c, p, hash(v as u32, k as u32) * PI);
        }
        // The stop: pulled towards you when the voice sings.
        let out = self.stops[v];
        let seat = pos2(r.left() + 31.0, r.top() + 41.0);
        let hit = Rect::from_center_size(seat, vec2(44.0, 50.0));
        controls::toggle(input, params, voice(v, ON), hit);
        c.circle_filled(seat, 15.0, rgb(92, 64, 24));
        c.circle_filled(seat + vec2(0.0, 0.8), 13.5, DARK);
        let face = seat + vec2(0.0, -1.0 + 5.0 * out);
        c.circle_filled(seat + vec2(1.5, 5.0 + 9.0 * out), 16.5 + out, black(70 + (50.0 * out) as u8));
        let size = 15.5 + 2.5 * out;
        for k in 0..4 {
            let t = k as f32 / 4.0;
            c.circle_filled(seat + (face - seat) * t, 13.0 + (size - 13.0) * t, mix(rgb(16, 10, 8), rgb(58, 36, 24), t));
        }
        c.circle_filled(face, size, rgb(38, 24, 17));
        c.circle_filled(face - vec2(0.0, 0.8), size - 1.2, rgb(78, 50, 34));
        c.circle_filled(face, size * 0.8, mix(rgb(70, 54, 44), colour, 0.15 + 0.85 * out));
        c.circle_filled(face, size * 0.68, mix(shade(IVORY, 0.72), IVORY, out));
        c.circle_filled(face - vec2(3.0, 3.5), size * 0.34, white(80));
        text(c, face.x, face.y, Align2::CENTER_CENTER, ["I", "II", "III", "IV"][v], 12.5, if out > 0.5 { INK } else { rgb(110, 92, 72) });
        if input.hovered(hit) {
            c.cursor(Cursor::PointingHand);
            c.tooltip(if out > 0.5 { "Push in to silence this voice" } else { "Pull out to let this voice sing" });
        }

        // The interval drum, seen through a slot.
        let id = voice(v, STEPS);
        let win = Rect::from_xyxy(r.left() + 54.0, r.top() + 15.0, r.right() - 8.0, r.top() + 68.0);
        let steps = params.get(id).round() as i32;
        let edge = input.pointer.map(|p| p.y - win.center().y).filter(|d| d.abs() > 9.0);
        // Two quick clicks at the edge are two steps, not a reset.
        let quick = edge.is_some() && input.double_clicked_in(win);
        let dragged = !quick && controls::knob(input, params, id, win, 0.006);
        if let Some(d) = edge.filter(|_| (quick || input.clicked(win)) && params.get(id).round() as i32 == steps) {
            params.set(id, (steps + if d < 0.0 { 1 } else { -1 }).clamp(-STEPS_MAX, STEPS_MAX) as f32);
        }
        if quick {
            params.end_edit(id);
        }
        c.rect_filled(win.expand(2.0), 3.0, rgb(92, 64, 24));
        c.rect_filled(win, 2.0, DARK);
        c.push_clip(win);
        c.vgradient(win, rgb(236, 226, 198), rgb(236, 226, 198));
        let at = self.drums[v];
        for s in (at.floor() as i32 - 2)..=(at.ceil() as i32 + 2) {
            if s.abs() > STEPS_MAX {
                continue;
            }
            // Around the drum: lines bunch up towards its edges.
            let a = (at - s as f32) * 0.72;
            if a.abs() > 1.45 {
                continue;
            }
            let y = win.center().y + a.sin() * 29.0;
            let ink = mix(if out > 0.5 { INK } else { rgb(120, 104, 84) }, rgb(196, 182, 150), (a.abs() * 0.8).min(0.7));
            let edge = win.center().y + ((at - s as f32 + 0.5) * 0.72).clamp(-1.5, 1.5).sin() * 29.0;
            c.line_segment([pos2(win.left(), edge), pos2(win.right(), edge)], Stroke::new(0.7, rgb(190, 174, 138)));
            text(c, win.center().x, y, Align2::CENTER_CENTER, &interval(s), if s.abs() == 7 { 8.2 } else { 10.0 } * (0.55 + 0.45 * a.cos()), ink);
        }
        c.gradient(win, false, &[(0.0, black(215)), (0.28, black(40)), (0.5, black(0)), (0.72, black(40)), (1.0, black(215))]);
        c.gradient(win, false, &[(0.0, white(0)), (0.36, white(0)), (0.43, white(46)), (0.5, white(0)), (1.0, white(0))]);
        c.pop_clip();
        for (x, d) in [(win.left(), 1.0), (win.right(), -1.0)] {
            let y = win.center().y;
            c.convex_polygon(&[pos2(x - 1.5 * d, y - 3.5), pos2(x + 2.5 * d, y), pos2(x - 1.5 * d, y + 3.5)], colour, CLEAR);
        }
        if input.hovered(win) || dragged {
            c.cursor(Cursor::ResizeVertical);
            c.tooltip("Roll the drum: drag, scroll, or click its top or bottom");
        }

        let (x0, x1) = (r.left() + 33.0, r.right() - 33.0);
        for (which, x, y, name) in [(LEVEL, x0, 92.0, "Level"), (PAN, x1, 92.0, "Pan"), (DETUNE, x0, 138.0, "Detune"), (DELAY, x1, 138.0, "Delay")] {
            self.brass_knob(c, input, params, voice(v, which), pos2(x, r.top() + y), name);
        }
    }

    fn roll(&self, c: &mut Canvas) {
        let a = roll_area();
        // The box behind the glass.
        c.rect_filled(a.expand(5.0), 3.0, rgb(74, 52, 20));
        c.rect_stroke(a.expand(4.0), 3.0, Stroke::new(1.4, rgb(214, 174, 94)));
        c.rect_filled(a.expand(1.5), 1.0, DARK);
        let sheet = Rect::from_xyxy(a.left() + 1.0, a.top(), a.right() - 1.0, a.bottom() - 9.0);
        c.push_clip(sheet);
        let shift = self.paper.rem_euclid(1280.0) / 128.0;
        c.image(IMG_PAPER, sheet, Rect::from_min_size(pos2(0.0, shift), vec2(sheet.width() / 128.0, sheet.height() / 128.0)), Color32::WHITE);
        // Ruled lines at every C, and the sprocket holes, travel with it.
        for n in (24..=KEY_HIGH).step_by(12) {
            let x = key_rect(n).left();
            c.line_segment([pos2(x, sheet.top()), pos2(x, sheet.bottom())], Stroke::new(0.6, rgb(196, 168, 120)));
        }
        let first = (self.paper / 14.0).floor();
        for k in 0..11 {
            let y = sheet.bottom() - (self.paper - (first - k as f32) * 14.0);
            for x in [sheet.left() + 1.8, sheet.right() - 1.8] {
                c.circle_filled(pos2(x, y), 1.1, rgb(70, 48, 28));
            }
        }
        for h in &self.holes {
            let (y0, y1) = (sheet.bottom() - (self.paper - h.from), sheet.bottom() - (self.paper - h.to));
            if y1 < sheet.top() - 2.0 || h.to - h.from < 0.9 {
                continue;
            }
            let x = key_rect(h.note as i32).center().x;
            // The note heard is a wide slot; the voices are narrower ones.
            let (w, col) = match h.lane {
                0 => (7.0, AMBER),
                l => (4.2, VOICE_COLOURS[l as usize - 1]),
            };
            let slot = Rect::from_xyxy(x - w * 0.5, y0, x + w * 0.5, y1.max(y0 + 2.0));
            c.rect_filled(slot.expand(0.9), 2.4, rgb(66, 40, 20));
            c.rect_filled(slot.translate(vec2(0.5, 0.9)), 2.0, col);
        }
        // The paper curves away over the take-up spool.
        c.gradient(sheet, false, &[(0.0, black(200)), (0.1, black(70)), (0.2, white(40)), (0.32, white(0)), (0.9, black(0)), (1.0, black(70))]);
        c.pop_clip();
        // The brass bar that punches it, one hole to a key.
        let bar = Rect::from_xyxy(a.left(), a.bottom() - 9.0, a.right(), a.bottom());
        c.image(IMG_BRASS, bar, Rect::from_xyxy(0.0, 0.0, 7.0, 0.07), BRASS);
        c.vgradient(bar, white(70), black(90));
        for n in KEY_LOW..=KEY_HIGH {
            let p = pos2(key_rect(n).center().x, bar.center().y);
            let d = self.down[n as usize];
            if d > 0.05 {
                c.circle_filled(p, 5.5, self.tint[n as usize].gamma_multiply(0.45 * d));
            }
            c.rect_filled(Rect::from_center_size(p, vec2(3.4, 5.0)), 1.2, mix(rgb(30, 18, 8), self.tint[n as usize], d));
        }
        // Glass.
        c.convex_polygon(&[pos2(a.left() + 90.0, a.top()), pos2(a.left() + 210.0, a.top()), pos2(a.left() + 130.0, a.bottom()), pos2(a.left() + 10.0, a.bottom())], white(13), CLEAR);
        c.convex_polygon(&[pos2(a.left() + 232.0, a.top()), pos2(a.left() + 256.0, a.top()), pos2(a.left() + 176.0, a.bottom()), pos2(a.left() + 152.0, a.bottom())], white(13), CLEAR);
    }

    fn keyboard(&self, c: &mut Canvas, input: &Input, params: &mut Params<'_>) {
        let area = keys_area();
        let low = params.get(LOWEST).round() as i32;
        // The fallboard, with the maker's name in gold.
        let board = Rect::from_xyxy(34.0, 358.0, W - 34.0, 392.0);
        wood(c, board, 0.77, 190);
        c.gradient(board, false, &[(0.0, black(120)), (0.2, white(26)), (0.5, black(0)), (1.0, black(130))]);
        gilt(c, W * 0.5, 373.0, Align2::CENTER_CENTER, "Descant", 22.0);

        let bed = Rect::from_xyxy(36.0, 392.0, W - 36.0, 490.0);
        c.rect_filled(bed, 1.0, DARK);
        // The rail the slide runs on, and the strip of red felt.
        c.vgradient(Rect::from_xyxy(36.0, 392.0, W - 36.0, 399.0), rgb(246, 214, 138), rgb(136, 98, 40));
        c.vgradient(Rect::from_xyxy(36.0, 399.0, W - 36.0, 405.0), rgb(168, 28, 24), rgb(108, 14, 14));
        for dark in [false, true] {
            for n in (KEY_LOW..=KEY_HIGH).filter(|n| is_black(*n) == dark) {
                let d = self.down[n as usize];
                let glow = self.tint[n as usize];
                // Keys without harmony lie in shadow.
                let dim = if n < low { 0.62 } else { 1.0 };
                let r = key_rect(n);
                if dark {
                    let r = Rect::from_xyxy(r.left(), r.top(), r.right(), r.bottom() + 2.0 * d);
                    c.rect_filled(Rect::from_xyxy(r.left() + 1.0, r.top(), r.right() + 2.5 - 1.5 * d, r.bottom() + 3.0 - 2.0 * d), 2.0, black(64));
                    c.rect_filled(r, 1.8, shade(rgb(20, 17, 17), dim));
                    let top = Rect::from_xyxy(r.left() + 1.6, r.top(), r.right() - 1.6, r.bottom() - 7.0 + 4.0 * d);
                    c.vgradient(top, shade(mix(rgb(48, 43, 42), glow, 0.25 * d), dim), shade(mix(rgb(78, 71, 69), glow, 0.8 * d), dim));
                    c.line_segment([top.left_bottom(), top.right_bottom()], Stroke::new(0.9, white(70)));
                } else {
                    let r = Rect::from_xyxy(r.left() + 0.5, r.top(), r.right() - 0.5, r.bottom() + 3.0 * d);
                    c.vgradient(r, shade(IVORY, 0.8 * dim), shade(mix(IVORY, glow, 0.5 * d), dim));
                    // The front of the key shows less as it goes down.
                    let lip = Rect::from_xyxy(r.left(), r.bottom() - 6.0 + 4.0 * d, r.right(), r.bottom());
                    c.rect_filled(lip, 0.5, shade(mix(rgb(196, 182, 150), glow, 0.5 * d), dim));
                    c.line_segment([lip.left_top(), lip.right_top()], Stroke::new(0.8, white((130.0 * dim) as u8)));
                    if d > 0.02 {
                        // Its neighbours shade a key that is down.
                        c.hgradient(Rect::from_xyxy(r.left(), r.top(), r.left() + 4.0, r.bottom()), black((110.0 * d) as u8), black(0));
                    }
                }
            }
        }
        for n in (24..=KEY_HIGH).step_by(12) {
            let r = key_rect(n);
            text(c, r.center().x, r.bottom() - 12.0, Align2::CENTER_CENTER, &note_name(n), 6.5, rgb(130, 112, 84));
        }
        c.vgradient(Rect::from_xyxy(area.left(), 405.0, area.right(), 414.0), black(130), black(0));

        // The slide: harmony starts here.
        let track = Rect::from_xyxy(area.left() - 6.0, 378.0, area.right() + 6.0, 404.0);
        let grab = input.held(track);
        if input.double_clicked_in(track) {
            params.reset(LOWEST);
        } else {
            if input.pressed_in(track) {
                params.begin_edit(LOWEST);
            }
            if let Some(p) = input.pointer.filter(|_| grab) {
                let away = |n: i32| (key_rect(n).left() - p.x).abs();
                let nearest = (KEY_LOW..=84).min_by(|a, b| away(*a).total_cmp(&away(*b)));
                params.set(LOWEST, nearest.unwrap_or(48) as f32);
            }
            if input.released_from(track) {
                params.end_edit(LOWEST);
            }
        }
        let hot = grab || input.hovered(track);
        let x = key_rect(low).left().max(area.left());
        let s = Rect::from_xyxy(x - 8.0, 386.0, x + 8.0, 403.0);
        c.rect_filled(s.translate(vec2(1.5, 2.5)), 2.5, black(130));
        c.gradient(s, true, &[(0.0, rgb(150, 108, 44)), (0.35, rgb(255, 234, 170)), (1.0, rgb(150, 108, 44))]);
        for k in -1..=1 {
            let gx = x + k as f32 * 3.5;
            c.line_segment([pos2(gx, 389.0), pos2(gx, 399.0)], Stroke::new(1.0, rgb(108, 74, 26)));
        }
        c.convex_polygon(&[pos2(x - 4.0, 403.0), pos2(x + 4.0, 403.0), pos2(x, 409.0)], rgb(226, 186, 104), CLEAR);
        let label = format!("Harmony from {} up", note_name(low));
        // Kept clear of the name in the middle.
        let left = x + 12.0 > W * 0.5 - 150.0 && x < W * 0.5 + 50.0;
        let (lx, al) = if left || x > W - 170.0 { (x - 13.0, Align2::RIGHT_CENTER) } else { (x + 13.0, Align2::LEFT_CENTER) };
        text(c, lx, 384.0, al, &label, 9.5, if hot { AMBER } else { GOLD });
        if hot {
            c.cursor(Cursor::ResizeHorizontal);
        }
    }

    /// Three brass pedals: down is on.
    fn pedals(&self, c: &mut Canvas, input: &Input, params: &mut Params<'_>) {
        let base = Rect::from_xyxy(0.0, 496.0, W, H);
        wood(c, base, 0.2, 205);
        c.vgradient(Rect::from_xyxy(0.0, 496.0, W, 506.0), black(170), black(0));
        let all = [
            (FOLLOW, 300.0, ["All notes", "Melody only"], ["Every note of a chord gets its harmony. Press for the highest note only", "Only the highest note gets a harmony. Press for every note"]),
            (SPEED, 490.0, ["Studio", "Live"], ["Clearest chords, longer delay. Press for live playing", "Half the delay, for playing live; low chords are less clear. Press for studio"]),
            (BYPASS, 680.0, ["Harmony on", "Bypassed"], ["Press to hear the sound without Descant", "Only the original sound plays. Press to bring Descant back"]),
        ];
        for (k, (id, x, names, tips)) in all.into_iter().enumerate() {
            let d = self.pedals[k];
            let hit = Rect::from_xyxy(x - 34.0, 498.0, x + 112.0, H - 2.0);
            controls::toggle(input, params, id, hit);
            // The slot in the board, then the pedal reaching out of it.
            c.rect_filled(Rect::from_xyxy(x - 11.0, 501.0, x + 11.0, 522.0), 3.0, DARK);
            let y = 508.0 + 7.0 * d;
            let toe = y + 34.0 - 3.0 * d;
            // A slim neck that spreads into a round toe.
            let part = |c: &mut Canvas, off: Vec2, g: f32, col: Color32| {
                let neck = [pos2(x - 5.0 - g, y), pos2(x + 5.0 + g, y), pos2(x + 10.0 + g, toe - 12.0), pos2(x - 10.0 - g, toe - 12.0)].map(|p| p + off);
                c.convex_polygon(&neck, col, CLEAR);
                let mut round = [pos2(0.0, 0.0); 28];
                for (i, p) in round.iter_mut().enumerate() {
                    let a = Vec2::angled(i as f32 / 28.0 * PI * 2.0);
                    // Between an ellipse and a box, like a worn casting.
                    let box_like = |v: f32| v.signum() * v.abs().powf(0.72);
                    *p = pos2(x + box_like(a.x) * (20.0 + g), toe - 9.0 + box_like(a.y) * (11.0 + g)) + off;
                }
                c.convex_polygon(&round, col, CLEAR);
            };
            part(c, vec2(2.5, 7.0 - 5.0 * d), 1.0, black(90));
            part(c, vec2(0.0, 3.0 - 1.5 * d), 0.6, rgb(104, 72, 26));
            part(c, vec2(0.0, 0.0), 0.6, rgb(252, 226, 158));
            part(c, vec2(0.0, 0.6), -0.4, shade(rgb(216, 174, 92), 1.0 - 0.12 * d));
            c.circle_filled(pos2(x - 6.0, toe - 11.0), 8.0, white(30));
            c.circle_filled(pos2(x - 8.0, toe - 13.0), 4.0, white(60));
            c.line_segment([pos2(x - 2.0, y + 2.0), pos2(x - 4.5, toe - 18.0)], Stroke::new(1.8, white(110)));
            let on = params.get(id) >= 0.5;
            let lamp = if k == 2 { !on } else { on };
            let p = pos2(x + 35.0, 528.0);
            c.circle_filled(p, 4.2, rgb(140, 102, 44));
            if lamp {
                c.circle_filled(p, 9.0, rgb(255, 150, 30).gamma_multiply(0.24));
            }
            c.circle_filled(p, 3.1, if lamp { rgb(255, 160, 40) } else { rgb(70, 36, 18) });
            c.circle_filled(p - vec2(0.8, 1.0), 1.0, white(if lamp { 220 } else { 80 }));
            gilt(c, x + 45.0, 528.0, Align2::LEFT_CENTER, names[on as usize], 11.5);
            if input.hovered(hit) {
                c.cursor(Cursor::PointingHand);
                c.tooltip(tips[on as usize]);
            }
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
            c.upload_image(IMG_WOOD, WOOD.0, WOOD.1, &walnut());
            c.upload_image(IMG_BRASS, 128, 128, &brushed());
            c.upload_image(IMG_PAPER, 128, 128, &paper());
        }
        self.animate(c, input.time, params);
        self.cabinet(c);
        self.key_dial(c, input, params);
        for v in 0..VOICES {
            let x = 254.0 + v as f32 * 124.0;
            self.voice_plate(c, input, params, v, Rect::from_xyxy(x, 30.0, x + 116.0, 204.0));
        }
        for (id, x, y, name) in [
            (BODY, 784.0, 58.0, "Body"),
            (TONE, 850.0, 58.0, "Tone"),
            (DRIFT, 916.0, 58.0, "Drift"),
            (DRY, 784.0, 142.0, "Original"),
            (HARMONY, 850.0, 142.0, "Harmony"),
            (OUTPUT, 916.0, 142.0, "Output"),
        ] {
            self.ebony_knob(c, input, params, id, pos2(x, y), if y < 100.0 { 18.0 } else { 22.0 }, name);
        }
        self.roll(c);
        self.keyboard(c, input, params);
        self.pedals(c, input, params);
    }
}
