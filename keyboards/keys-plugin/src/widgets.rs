//! Pointer handling for one control.

use crate::gfx::*;
use crate::layout::*;
use crate::paint::*;
use crate::Knob;
use egui::{self, Id, Sense};
use keys_dsp::Spec;
use nice_plug::context::gui::GuiContext;

#[allow(clippy::too_many_arguments)]
pub fn control(c: &Canvas, ui: &mut egui::Ui, gui: &GuiContext, t: &Theme, spec: &Spec, k: &Knob, look: Look, cell: Rect) {
    let id = Id::unique(("control", spec.id));
    let sense = match look {
        Look::Tab(_) | Look::Rocker(_) => Sense::click(),
        _ => Sense::click_and_drag(),
    };
    let resp = ui.interact(c.map_rect(cell), id, sense);
    // Safety: `k` is part of the plugin's parameters, which outlive its editor.
    let begin = || unsafe { gui.raw_begin_set_parameter(k.ptr()) };
    let set = |v: f32| unsafe { gui.raw_set_parameter_normalized(k.ptr(), v.clamp(0.0, 1.0)) };
    let end = || unsafe { gui.raw_end_set_parameter(k.ptr()) };
    let tap = |v: f32| {
        begin();
        set(v);
        end();
    };
    let value = k.normalized();
    let steps = steps_of(spec);

    match look {
        Look::Tab(_) | Look::Rocker(_) => {
            if resp.clicked() {
                tap(1.0 - value.round());
            }
        }
        _ => {
            // Dragging moves a shadow value, so stepped controls do not stick.
            if resp.drag_started() {
                begin();
                ui.data_mut(|d| d.insert_temp(id, value));
            }
            if resp.dragged() {
                let fine = ui.input(|i| i.modifiers.shift);
                let d = resp.drag_delta() / c.scale;
                let travel = if matches!(look, Look::Bar(_)) { d.y / bar_travel(cell) } else { (d.x - d.y) / if steps > 0.0 { 110.0 } else { 170.0 } };
                let shadow = (ui.data(|m| m.get_temp(id)).unwrap_or(value) + travel * if fine { 0.15 } else { 1.0 }).clamp(0.0, 1.0);
                ui.data_mut(|m| m.insert_temp(id, shadow));
                set(shadow);
            }
            if resp.drag_stopped() {
                end();
            }
            if resp.double_clicked() {
                tap(k.normalize(spec.default));
            } else if resp.clicked() && matches!(look, Look::Rotary) {
                if let Some(p) = resp.interact_pointer_pos() {
                    tap(rotary_pick(cell, look, steps, value, c.unmap(p)));
                }
            }
            if resp.hovered() {
                let wheel = ui.input(|i| i.smooth_scroll_delta.y);
                if wheel != 0.0 && steps == 0.0 {
                    tap(value + wheel * 0.0006);
                }
            }
        }
    }

    let hot = resp.hovered() || resp.dragged();
    // Under the pointer, the label turns into the value.
    let label = if hot && !matches!(look, Look::Rotary | Look::Tab(_) | Look::Rocker(_)) { k.text() } else { short(spec.name).to_string() };
    paint_control(c, t, spec, look, cell, value, &label, hot);
}
