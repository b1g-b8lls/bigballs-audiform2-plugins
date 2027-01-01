//! The drawing types and calls the shared panel code uses, on egui.

pub use egui::{Align2, Color32, Pos2, Rect, Stroke, Vec2};
use egui::{CornerRadius, FontFamily, FontId, StrokeKind};

/// Draws in the panel's own coordinates, whatever size the window is.
pub struct Canvas {
    pub p: egui::Painter,
    pub origin: Pos2,
    pub scale: f32,
}

impl Canvas {
    pub fn map(&self, p: Pos2) -> Pos2 {
        self.origin + p.to_vec2() * self.scale
    }
    pub fn unmap(&self, p: Pos2) -> Pos2 {
        ((p - self.origin) / self.scale).to_pos2()
    }
    pub fn map_rect(&self, r: Rect) -> Rect {
        Rect::from_min_max(self.map(r.min), self.map(r.max))
    }
    pub fn rect(&self, r: Rect, round: f32, fill: Color32, line: Stroke) {
        let line = Stroke::new(line.width * self.scale, line.color);
        self.p.rect(self.map_rect(r), CornerRadius::same((round * self.scale) as u8), fill, line, StrokeKind::Inside);
    }
    pub fn circle(&self, at: Pos2, r: f32, fill: Color32) {
        self.p.circle_filled(self.map(at), r * self.scale, fill);
    }
    pub fn line(&self, a: Pos2, b: Pos2, width: f32, color: Color32) {
        self.p.line_segment([self.map(a), self.map(b)], Stroke::new(width * self.scale, color));
    }
    pub fn poly(&self, points: &[Pos2], fill: Color32) {
        self.p.add(egui::Shape::convex_polygon(points.iter().map(|p| self.map(*p)).collect(), fill, Stroke::NONE));
    }
    pub fn path(&self, points: &[Pos2], width: f32, color: Color32) {
        let points = points.iter().map(|p| self.map(*p)).collect();
        self.p.add(egui::Shape::line(points, Stroke::new(width * self.scale, color)));
    }
    pub fn text(&self, at: Pos2, align: Align2, text: &str, size: f32, color: Color32) -> Rect {
        self.p.text(self.map(at), align, text, FontId::new(size * self.scale, FontFamily::Proportional), color)
    }
    pub fn script(&self, at: Pos2, align: Align2, text: &str, size: f32, color: Color32) -> Rect {
        self.p.text(self.map(at), align, text, FontId::new(size * self.scale, FontFamily::Name("script".into())), color)
    }
    /// Text with only so much room. The panel's own font is narrow enough to need no care.
    pub fn label(&self, at: Pos2, align: Align2, text: &str, size: f32, _room: f32, color: Color32) {
        self.text(at, align, text, size, color);
    }
    pub fn gradient(&self, r: Rect, top: Color32, low: Color32) {
        let r = self.map_rect(r);
        let mut m = egui::Mesh::default();
        m.colored_vertex(r.left_top(), top);
        m.colored_vertex(r.right_top(), top);
        m.colored_vertex(r.right_bottom(), low);
        m.colored_vertex(r.left_bottom(), low);
        m.add_triangle(0, 1, 2);
        m.add_triangle(0, 2, 3);
        self.p.add(m);
    }
}
