//! The drawing types and calls the shared panel code uses, on AudiForm 2's canvas.

use af2_plugin::editor::{self as ed, FontId, Input, Rounding};
pub use af2_plugin::editor::{Align2, Color32, Pos2, Rect, Stroke, Vec2};
use std::cell::RefCell;

/// AudiForm 2 writes in its own font, which is wider than the panel was drawn for.
const FONT: f32 = 0.86;

pub struct Canvas<'a> {
    pub c: RefCell<&'a mut ed::Canvas>,
    pub input: &'a Input,
}

impl Canvas<'_> {
    pub fn rect(&self, r: Rect, round: f32, fill: Color32, line: Stroke) {
        let mut c = self.c.borrow_mut();
        if fill.a() > 0 {
            c.rect_filled(r, Rounding::same(round), fill);
        }
        if line.width > 0.0 {
            c.rect_stroke(r.shrink(line.width * 0.5), Rounding::same(round), line);
        }
    }
    pub fn circle(&self, at: Pos2, r: f32, fill: Color32) {
        self.c.borrow_mut().circle_filled(at, r, fill);
    }
    pub fn line(&self, a: Pos2, b: Pos2, width: f32, color: Color32) {
        self.c.borrow_mut().line_segment([a, b], Stroke::new(width, color));
    }
    pub fn path(&self, points: &[Pos2], width: f32, color: Color32) {
        self.c.borrow_mut().line(points, Stroke::new(width, color));
    }
    pub fn poly(&self, points: &[Pos2], fill: Color32) {
        self.c.borrow_mut().convex_polygon(points, fill, Stroke::NONE);
    }
    pub fn gradient(&self, r: Rect, top: Color32, low: Color32) {
        self.c.borrow_mut().vgradient(r, top, low);
    }
    pub fn text(&self, at: Pos2, align: Align2, text: &str, size: f32, color: Color32) {
        self.c.borrow_mut().text(at, align, text, FontId::proportional(size * FONT), color);
    }
    /// Text that shrinks to the room there is.
    pub fn label(&self, at: Pos2, align: Align2, text: &str, size: f32, room: f32, color: Color32) {
        let wide = self.width(text, size);
        self.text(at, align, text, size * (room / wide.max(1.0)).min(1.0), color);
    }
    pub fn width(&self, text: &str, size: f32) -> f32 {
        self.input.text_width(text, FontId::proportional(size * FONT))
    }
}
