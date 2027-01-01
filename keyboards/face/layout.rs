//! What a panel is made of: rows of titled groups of controls. Compiled into both
//! the VST3 and the AudiForm 2 wrapper, each with its own drawing types.

use crate::gfx::*;
use keys_dsp::Info;

#[derive(Clone, Copy)]
pub enum Look {
    Knob,
    Big,
    /// A rotary switch with its positions written around it.
    Rotary,
    Bar(Color32),
    /// An organ-style tilting tab.
    Tab(Color32),
    Rocker(Color32),
}

pub struct Item(pub &'static str, pub Look);

pub struct Group {
    pub title: &'static str,
    pub rows: &'static [&'static [Item]],
}

pub struct Theme {
    pub face: Color32,
    pub face_low: Color32,
    pub ink: Color32,
    pub dim: Color32,
    pub accent: Color32,
    pub wood: Color32,
    pub knob: Color32,
    pub cap: Color32,
    pub pointer: Color32,
    /// Filled boxes behind the groups instead of outlines.
    pub inset: Option<Color32>,
}

pub struct Panel {
    pub size: (f32, f32),
    pub title: &'static str,
    pub tagline: &'static str,
    pub theme: Theme,
    /// Each row: its height, and the groups in it.
    pub rows: &'static [(f32, &'static [Group])],
}

impl Panel {
    pub fn group_of(&self, id: &str) -> &'static str {
        self.rows.iter().flat_map(|r| r.1).find(|g| g.rows.iter().flat_map(|r| r.iter()).any(|i| i.0 == id)).map_or("", |g| g.title)
    }
    pub fn has(&self, id: &str) -> bool {
        self.rows.iter().flat_map(|r| r.1).flat_map(|g| g.rows).flat_map(|r| r.iter()).any(|i| i.0 == id)
    }
}

pub const fn rgb(hex: u32) -> Color32 {
    Color32::from_rgb((hex >> 16) as u8, (hex >> 8) as u8, hex as u8)
}

pub const HEADER: f32 = 58.0;
pub const KEYS: f32 = 92.0;
pub const CHEEK: f32 = 22.0;

fn width(l: Look) -> f32 {
    match l {
        Look::Knob => 62.0,
        Look::Big => 80.0,
        Look::Rotary => 112.0,
        Look::Bar(_) => 36.0,
        Look::Tab(_) => 62.0,
        Look::Rocker(_) => 52.0,
    }
}

/// Every group with its outline, and every control with its cell.
pub fn place(panel: &'static Panel, mut group: impl FnMut(&'static Group, Rect), mut item: impl FnMut(&'static Item, Rect)) {
    let mut y = HEADER;
    for (height, groups) in panel.rows {
        let left = CHEEK + 12.0;
        let span = panel.size.0 - 2.0 * left - 8.0 * (groups.len() - 1) as f32;
        let need = |g: &Group| g.rows.iter().map(|r| r.iter().map(|i| width(i.1)).sum::<f32>()).fold(0.0, f32::max) + 14.0;
        let total: f32 = groups.iter().map(need).sum();
        let mut x = left;
        for g in groups.iter() {
            let gw = span * need(g) / total;
            let area = Rect::from_min_size(Pos2::new(x, y + 4.0), Vec2::new(gw, height - 8.0));
            group(g, area);
            let inner = Rect::from_min_max(area.min + Vec2::new(5.0, 21.0), area.max - Vec2::new(5.0, 3.0));
            let rh = inner.height() / g.rows.len() as f32;
            for (ri, row) in g.rows.iter().enumerate() {
                let need: f32 = row.iter().map(|i| width(i.1)).sum();
                let stretch = inner.width() / need;
                let mut ix = inner.left();
                for i in row.iter() {
                    let iw = width(i.1) * stretch;
                    item(i, Rect::from_min_size(Pos2::new(ix, inner.top() + ri as f32 * rh), Vec2::new(iw, rh)));
                    ix += iw;
                }
            }
            x += gw + 8.0;
        }
        y += height;
    }
}

pub fn keys_area(panel: &Panel) -> Rect {
    let (w, h) = panel.size;
    Rect::from_min_max(Pos2::new(CHEEK + 6.0, h - KEYS), Pos2::new(w - CHEEK - 6.0, h - 4.0))
}

pub fn is_black(n: u8) -> bool {
    matches!(n % 12, 1 | 3 | 6 | 8 | 10)
}

pub fn key_rects(info: &Info, area: Rect) -> Vec<(u8, Rect)> {
    let whites = (info.low..=info.high).filter(|n| !is_black(*n)).count() as f32;
    let kw = area.width() / whites;
    let mut x = area.left();
    let mut keys = Vec::new();
    for n in info.low..=info.high {
        if is_black(n) {
            keys.push((n, Rect::from_min_size(Pos2::new(x - kw * 0.3, area.top()), Vec2::new(kw * 0.6, area.height() * 0.6))));
        } else {
            keys.push((n, Rect::from_min_size(Pos2::new(x, area.top()), Vec2::new(kw, area.height()))));
            x += kw;
        }
    }
    keys
}

pub fn key_at(keys: &[(u8, Rect)], p: Pos2) -> Option<u8> {
    let over = |b: bool| keys.iter().find(|(n, r)| is_black(*n) == b && r.contains(p)).map(|k| k.0);
    over(true).or_else(|| over(false))
}

/// The preset box in the header: all of it, and its two arrows.
pub fn preset_box(w: f32) -> (Rect, [Rect; 2]) {
    let right = w - CHEEK - 18.0;
    let all = Rect::from_min_max(Pos2::new(right - 232.0, 15.0), Pos2::new(right, 43.0));
    let arrow = |x: f32| Rect::from_min_size(Pos2::new(x, all.top()), Vec2::new(28.0, all.height()));
    (all, [arrow(all.left()), arrow(all.right() - 28.0)])
}

/// The open preset list: all of it, and a row for each preset.
pub fn preset_rows(w: f32, n: usize) -> (Rect, Vec<Rect>) {
    let right = w - CHEEK - 18.0;
    let area = Rect::from_min_size(Pos2::new(right - 232.0, 46.0), Vec2::new(232.0, n as f32 * 25.0 + 8.0));
    let rows = (0..n).map(|i| Rect::from_min_size(area.min + Vec2::new(4.0, 4.0 + i as f32 * 25.0), Vec2::new(224.0, 25.0))).collect();
    (area, rows)
}
