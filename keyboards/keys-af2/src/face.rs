//! The panel inside AudiForm 2: pointer handling around the shared painting code.

use crate::gfx::*;
use crate::layout::*;
use crate::paint::*;
use crate::{text_of, Shared};
use ab_glyph::{Font, FontRef, ScaleFont};
use af2_plugin::editor::{self as ed, Editor, Input, Params};
use keys_dsp::{Info, Kind, Spec};
use std::sync::atomic::Ordering;
use std::sync::Arc;

const NAMEPLATE: u32 = 1;
/// Pixels of the nameplate picture to one unit of the panel.
const SHARP: f32 = 3.0;
const WHOLE: [f32; 4] = [0.0, 0.0, 1.0, 1.0];

struct Plate {
    w: u32,
    h: u32,
    rgba: Vec<u8>,
}

/// The script nameplate as a white picture, since panels can only write in the host's font.
fn nameplate(text: &str) -> Plate {
    let font = FontRef::try_from_slice(include_bytes!("../../keys-plugin/assets/Yellowtail-Regular.ttf")).expect("the font is built in");
    let f = font.as_scaled(font.pt_to_px_scale(31.0 * 0.75 * SHARP).unwrap_or((31.0 * SHARP).into()));
    let (pad, mut x) = (4.0, 4.0);
    let mut glyphs = Vec::new();
    let mut last = None;
    for ch in text.chars() {
        let id = f.glyph_id(ch);
        x += last.map_or(0.0, |l| f.kern(l, id));
        glyphs.push(id.with_scale_and_position(f.scale(), ab_glyph::point(x, pad + f.ascent())));
        x += f.h_advance(id);
        last = Some(id);
    }
    // Script letters lean out of their own boxes.
    let (w, h) = ((x + pad + 8.0).ceil() as u32, (f.height() + 2.0 * pad).ceil() as u32);
    let mut rgba: Vec<u8> = [255, 255, 255, 0].repeat((w * h) as usize);
    for o in glyphs.into_iter().filter_map(|g| f.outline_glyph(g)) {
        let at = o.px_bounds().min;
        o.draw(|gx, gy, cover| {
            let (px, py) = (at.x as i64 + gx as i64, at.y as i64 + gy as i64);
            if (0..w as i64).contains(&px) && (0..h as i64).contains(&py) {
                let a = &mut rgba[(py as usize * w as usize + px as usize) * 4 + 3];
                *a = (*a).max((cover.min(1.0) * 255.0) as u8);
            }
        });
    }
    Plate { w, h, rgba }
}

/// The same travel as the VST3 panel, where low ends of wide ranges get more room.
pub fn travel_of(s: &Spec, v: f32) -> f32 {
    match s.kind {
        Kind::Knob { min, max, skew, .. } => ((v - min) / (max - min)).clamp(0.0, 1.0).powf(skew),
        Kind::Switch => v,
        _ => v / steps_of(s),
    }
}

pub fn value_at(s: &Spec, t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    match s.kind {
        Kind::Knob { min, max, skew, .. } => min + (max - min) * t.powf(1.0 / skew),
        Kind::Switch => t.round(),
        _ => (t * steps_of(s)).round(),
    }
}

pub struct Face {
    panel: &'static Panel,
    info: &'static Info,
    shared: Arc<Shared>,
    plate: Plate,
    list_open: bool,
    /// The control being dragged and where its pointer would be between steps.
    drag: Option<(usize, f32)>,
    /// When each engine was last seen running: its beat, and the time.
    seen: [(u32, f64); 2],
}

impl Face {
    pub fn new(panel: &'static Panel, info: &'static Info, shared: Arc<Shared>) -> Self {
        Face { panel, info, shared, plate: nameplate(panel.title), list_open: false, drag: None, seen: [(0, -1.0); 2] }
    }

    fn current_preset(&self, params: &Params<'_>) -> Option<usize> {
        self.info.presets.iter().position(|p| {
            let want = self.info.preset_values(p);
            self.info.params.iter().zip(want).enumerate().all(|(i, (s, v))| (travel_of(s, params.get(i as u32)) - travel_of(s, v)).abs() < 5e-4)
        })
    }

    /// All inside one gesture, which makes it one step to undo.
    fn load_preset(&self, params: &mut Params<'_>, i: usize) {
        let want = self.info.preset_values(&self.info.presets[i]);
        for id in 0..want.len() as u32 {
            params.begin_edit(id);
        }
        for (id, v) in want.iter().enumerate() {
            params.set(id as u32, *v);
        }
        for id in 0..want.len() as u32 {
            params.end_edit(id);
        }
    }

    fn header(&mut self, c: &Canvas, input: &Input, params: &mut Params<'_>, w: f32) {
        let t = &self.panel.theme;
        let p = &self.plate;
        let (pw, ph) = (p.w as f32 / SHARP, p.h as f32 / SHARP);
        {
            let mut raw = c.c.borrow_mut();
            raw.upload_image(NAMEPLATE, p.w, p.h, &p.rgba);
            let at = Rect::from_min_size(Pos2::new(CHEEK + 17.0, 29.0 - ph * 0.5), Vec2::new(pw, ph));
            raw.image(NAMEPLATE, at, Rect::from_xyxy(WHOLE[0], WHOLE[1], WHOLE[2], WHOLE[3]), t.ink);
        }
        let (all, arrows) = preset_box(w);
        let x = CHEEK + 18.0 + pw + 12.0;
        c.label(Pos2::new(x, 33.0), Align2::LEFT_CENTER, self.panel.tagline, 12.5, all.left() - x - 12.0, t.dim);

        let current = self.current_preset(params);
        let n = self.info.presets.len();
        let name = current.map_or("Edited", |i| self.info.presets[i].name);
        paint_presets(c, t, w, name, arrows.map(|a| input.hovered(a)));
        for (side, step) in [(0, n - 1), (1, 1)] {
            if input.clicked(arrows[side]) {
                let base = current.unwrap_or(if side == 0 { 0 } else { n - 1 });
                self.load_preset(params, (base + step) % n);
            }
        }
        let mid = Rect::from_min_max(all.min + Vec2::new(28.0, 0.0), all.max - Vec2::new(28.0, 0.0));
        if input.clicked(mid) {
            self.list_open = !self.list_open;
        }
    }

    fn preset_list(&mut self, c: &Canvas, input: &Input, params: &mut Params<'_>, w: f32) {
        let t = &self.panel.theme;
        let (area, rows) = preset_rows(w, self.info.presets.len());
        c.rect(area, 4.0, t.face_low, Stroke::new(1.0, t.accent));
        let current = self.current_preset(params);
        let mut picked = None;
        for (i, (p, row)) in self.info.presets.iter().zip(rows).enumerate() {
            if input.hovered(row) {
                c.rect(row, 3.0, t.accent.gamma_multiply(0.3), Stroke::NONE);
            }
            let col = if current == Some(i) { t.accent } else { t.ink };
            c.label(row.left_center() + Vec2::new(10.0, 0.0), Align2::LEFT_CENTER, p.name, 14.0, 204.0, col);
            if input.clicked(row) {
                picked = Some(i);
            }
        }
        if let Some(i) = picked {
            self.load_preset(params, i);
            self.list_open = false;
        } else if input.released && !input.press_in(area) && !input.press_in(preset_box(w).0) {
            self.list_open = false;
        }
    }

    fn keyboard(&mut self, c: &Canvas, input: &Input, free: bool) {
        let area = keys_area(self.panel);
        let keys = key_rects(self.info, area);
        let hit = input.pointer.filter(|_| free && input.held(area)).and_then(|p| key_at(&keys, p));
        self.shared.clicked.put(hit.map_or(0, |n| 1u128 << n));
        // An engine that is not being run leaves its last keys behind: those are not lit.
        let mut lit = 0;
        let mut running = false;
        for (i, seen) in self.seen.iter_mut().enumerate() {
            let beat = self.shared.beat[i].load(Ordering::Relaxed);
            if beat != seen.0 {
                *seen = (beat, input.time);
            }
            if seen.1 >= 0.0 && input.time - seen.1 < 0.4 {
                lit |= self.shared.lit[i].get();
                running = true;
            }
        }
        paint_keys(c, &self.panel.theme, &keys, area, lit);
        if hit.is_some() && !running {
            let note = Rect::from_center_size(area.center(), Vec2::new(380.0, 30.0));
            c.rect(note, 5.0, rgb(0x0b0a09), Stroke::new(1.0, self.panel.theme.accent));
            c.label(note.center(), Align2::CENTER_CENTER, "Arm this track for recording to hear these keys", 14.0, 360.0, rgb(0xf3ead6));
        }
    }

    fn control(&mut self, c: &Canvas, input: &Input, params: &mut Params<'_>, i: usize, look: Look, cell: Rect, free: bool) {
        let spec = &self.info.params[i];
        let steps = steps_of(spec);
        let id = i as u32;
        let mut value = travel_of(spec, params.get(id));
        if free {
            match look {
                Look::Tab(_) | Look::Rocker(_) => {
                    if input.clicked(cell) {
                        tap(params, i, 1.0 - value.round());
                    }
                }
                _ => {
                    if input.pressed_in(cell) {
                        self.drag = Some((i, value));
                        params.begin_edit(id);
                    }
                    if let Some((_, shadow)) = self.drag.as_mut().filter(|d| d.0 == i) {
                        // Dragging moves a shadow value, so stepped controls do not stick.
                        if input.held(cell) && input.drag_delta != Vec2::ZERO {
                            let d = input.drag_delta;
                            let travel = if matches!(look, Look::Bar(_)) { d.y / bar_travel(cell) } else { (d.x - d.y) / if steps > 0.0 { 110.0 } else { 170.0 } };
                            *shadow = (*shadow + travel * if input.fine() { 0.15 } else { 1.0 }).clamp(0.0, 1.0);
                            params.set(id, value_at(spec, *shadow));
                        }
                        if input.released || !input.down {
                            params.end_edit(id);
                            self.drag = None;
                        }
                    }
                    let still = input.press_origin.zip(input.pointer).is_some_and(|(a, b)| a.distance(b) < 4.0);
                    if input.double_clicked_in(cell) {
                        tap(params, i, spec.default);
                    } else if input.clicked(cell) && still && matches!(look, Look::Rotary) {
                        if let Some(p) = input.pointer {
                            tap(params, i, value_at(spec, rotary_pick(cell, look, steps, value, p)));
                        }
                    } else if !input.down && steps == 0.0 && input.wheel.y != 0.0 && input.hovered(cell) {
                        tap(params, i, value_at(spec, value + input.wheel.y * 0.02));
                    }
                }
            }
            value = travel_of(spec, params.get(id));
        }
        let hot = free && (input.hovered(cell) || self.drag.is_some_and(|d| d.0 == i));
        let label = if hot && !matches!(look, Look::Rotary | Look::Tab(_) | Look::Rocker(_)) {
            text_of(spec, params.get(id)).unwrap_or_else(|| params.text(id))
        } else {
            short(spec.name).to_string()
        };
        paint_control(c, &self.panel.theme, spec, look, cell, value, &label, hot);
    }
}

fn tap(params: &mut Params<'_>, i: usize, v: f32) {
    let id = i as u32;
    params.begin_edit(id);
    params.set(id, v);
    params.end_edit(id);
}

impl Editor for Face {
    fn size(&self) -> (f32, f32) {
        self.panel.size
    }

    fn draw(&mut self, canvas: &mut ed::Canvas, input: &Input, params: &mut Params<'_>) {
        let (w, h) = self.panel.size;
        let t = &self.panel.theme;
        let c = Canvas { c: canvas.into(), input };
        // What lies under the open list gets no clicks.
        let free = !self.list_open;
        c.gradient(Rect::from_min_size(Pos2::ZERO, Vec2::new(w, h)), t.face, t.face_low);
        place(self.panel, |g, area| paint_group(&c, t, g, area), |item, cell| {
            if let Some(i) = self.info.index(item.0) {
                self.control(&c, input, params, i, item.1, cell, free);
            }
        });
        self.keyboard(&c, input, free);
        for x in [0.0, w - CHEEK] {
            wood(&c, Rect::from_min_size(Pos2::new(x, 0.0), Vec2::new(CHEEK, h)), t.wood);
        }
        self.header(&c, input, params, w);
        if !free {
            self.preset_list(&c, input, params, w);
        }
        canvas.repaint_after(0.04);
    }
}

impl Drop for Face {
    fn drop(&mut self) {
        self.shared.clicked.put(0);
    }
}
