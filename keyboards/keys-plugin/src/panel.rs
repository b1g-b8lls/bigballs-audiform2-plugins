//! The panel in its own window: pointer handling around the shared painting code.

use crate::gfx::*;
use crate::layout::*;
use crate::paint::*;
use crate::widgets::control;
use crate::{bits, put, Knobs, Shared};
use keys_dsp::Info;
use egui::{self, CornerRadius, FontFamily, Id, Sense};
use nice_plug_egui::{baseview, Frame, NiceEguiApp};
use nice_plug::context::gui::GuiContext;
use std::sync::Arc;
use std::time::Duration;

pub struct PanelApp {
    panel: &'static Panel,
    info: &'static Info,
    params: Arc<Knobs>,
    shared: Arc<Shared>,
    gui: Option<GuiContext>,
    list_open: bool,
}

impl PanelApp {
    pub fn new(panel: &'static Panel, info: &'static Info, params: Arc<Knobs>, shared: Arc<Shared>) -> Self {
        PanelApp { panel, info, params, shared, gui: None, list_open: false }
    }

    fn current_preset(&self) -> Option<usize> {
        self.info.presets.iter().position(|p| {
            let want = self.info.preset_values(p);
            self.params.all.iter().zip(want).all(|(k, w)| (k.normalized() - k.normalize(w)).abs() < 2e-4)
        })
    }

    fn load_preset(&self, i: usize) {
        let Some(gui) = &self.gui else { return };
        for (k, v) in self.params.all.iter().zip(self.info.preset_values(&self.info.presets[i])) {
            // Safety: the pointers belong to `self.params`, which outlives this call.
            unsafe {
                gui.raw_begin_set_parameter(k.ptr());
                gui.raw_set_parameter_normalized(k.ptr(), k.normalize(v));
                gui.raw_end_set_parameter(k.ptr());
            }
        }
    }

    fn header(&mut self, c: &Canvas, ui: &mut egui::Ui, w: f32) {
        let t = &self.panel.theme;
        let r = c.script(Pos2::new(CHEEK + 18.0, 29.0), Align2::LEFT_CENTER, self.panel.title, 31.0, t.ink);
        c.text(Pos2::new(c.unmap(r.right_center()).x + 16.0, 33.0), Align2::LEFT_CENTER, self.panel.tagline, 12.5, t.dim);

        let (all, arrows) = preset_box(w);
        let current = self.current_preset();
        let n = self.info.presets.len();
        let mut hot = [false; 2];
        for (side, step) in [(0, n - 1), (1, 1)] {
            let resp = ui.interact(c.map_rect(arrows[side]), Id::unique(("step", side)), Sense::click());
            hot[side] = resp.hovered();
            if resp.clicked() {
                let base = current.unwrap_or(if side == 0 { 0 } else { n - 1 });
                self.load_preset((base + step) % n);
            }
        }
        paint_presets(c, t, w, current.map_or("Edited", |i| self.info.presets[i].name), hot);
        let mid = Rect::from_min_max(all.min + Vec2::new(28.0, 0.0), all.max - Vec2::new(28.0, 0.0));
        if ui.interact(c.map_rect(mid), Id::unique("preset"), Sense::click()).clicked() {
            self.list_open = !self.list_open;
        }
    }

    fn preset_list(&mut self, c: &Canvas, ui: &mut egui::Ui, w: f32) {
        let t = &self.panel.theme;
        let (area, rows) = preset_rows(w, self.info.presets.len());
        c.rect(area, 4.0, t.face_low, Stroke::new(1.0, t.accent));
        let current = self.current_preset();
        for (i, (p, row)) in self.info.presets.iter().zip(rows).enumerate() {
            let resp = ui.interact(c.map_rect(row), Id::unique(("preset", i)), Sense::click());
            if resp.hovered() {
                c.rect(row, 3.0, t.accent.gamma_multiply(0.3), Stroke::NONE);
            }
            let col = if current == Some(i) { t.accent } else { t.ink };
            c.text(row.left_center() + Vec2::new(10.0, 0.0), Align2::LEFT_CENTER, p.name, 14.0, col);
            if resp.clicked() {
                self.load_preset(i);
                self.list_open = false;
            }
        }
        if ui.input(|i| i.pointer.any_pressed()) {
            let inside = ui.input(|i| i.pointer.interact_pos()).is_some_and(|p| {
                let p = c.unmap(p);
                area.contains(p) || (p.y < 46.0 && p.x > area.left())
            });
            if !inside {
                self.list_open = false;
            }
        }
    }

    fn keyboard(&self, c: &Canvas, ui: &mut egui::Ui) {
        let area = keys_area(self.panel);
        let keys = key_rects(self.info, area);
        let resp = ui.interact(c.map_rect(area), Id::unique("keyboard"), Sense::click_and_drag());
        let at = (resp.is_pointer_button_down_on()).then(|| resp.interact_pointer_pos()).flatten().map(|p| c.unmap(p));
        put(&self.shared.clicked, at.and_then(|p| key_at(&keys, p)).map_or(0, |n| 1u128 << n));
        paint_keys(c, &self.panel.theme, &keys, area, bits(&self.shared.lit));
    }

    fn groups(&self, c: &Canvas, ui: &mut egui::Ui) {
        let t = &self.panel.theme;
        let Some(gui) = &self.gui else { return };
        place(self.panel, |g, area| paint_group(c, t, g, area), |item, cell| {
            if let Some(i) = self.info.index(item.0) {
                control(c, ui, gui, t, &self.params.specs[i], &self.params.all[i], item.1, cell);
            }
        });
    }
}

impl NiceEguiApp for PanelApp {
    fn build(&mut self, ctx: egui::Context, gui: GuiContext, _: &mut Frame) -> Result<(), baseview::HandlerError> {
        let mut fonts = egui::FontDefinitions::empty();
        for (name, data, family) in [
            ("label", &include_bytes!("../assets/BarlowSemiCondensed-Medium.ttf")[..], FontFamily::Proportional),
            ("script", &include_bytes!("../assets/Yellowtail-Regular.ttf")[..], FontFamily::Name("script".into())),
        ] {
            fonts.font_data.insert(name.into(), Arc::new(egui::FontData::from_static(data)));
            fonts.families.insert(family, vec![name.into()]);
        }
        fonts.families.insert(FontFamily::Monospace, vec!["label".into()]);
        ctx.set_fonts(fonts);
        self.gui = Some(gui);
        Ok(())
    }

    fn ui(&mut self, ui: &mut egui::Ui, _: &mut Frame) {
        let (w, h) = self.panel.size;
        let view = ui.ctx().content_rect();
        let scale = (view.width() / w).min(view.height() / h);
        let origin = view.center() - Vec2::new(w, h) * scale * 0.5;
        let c = Canvas { p: ui.painter().clone(), origin, scale };
        let t = &self.panel.theme;
        c.p.rect_filled(view, CornerRadius::ZERO, rgb(0x0b0a09));
        c.gradient(Rect::from_min_size(Pos2::ZERO, Vec2::new(w, h)), t.face, t.face_low);
        self.groups(&c, ui);
        self.keyboard(&c, ui);
        for x in [0.0, w - CHEEK] {
            wood(&c, Rect::from_min_size(Pos2::new(x, 0.0), Vec2::new(CHEEK, h)), t.wood);
        }
        self.header(&c, ui, w);
        if self.list_open {
            self.preset_list(&c, ui, w);
        }
        ui.ctx().request_repaint_after(Duration::from_millis(33));
    }

    fn editor_closed(&mut self) {
        put(&self.shared.clicked, 0);
        self.gui = None;
    }
}
