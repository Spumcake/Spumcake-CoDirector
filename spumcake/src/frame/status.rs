//! The status bar: the hint for what is under the pointer, the registered items such as the jobs running,
//! the active document's own items, and the zoom, which opens zoom presets.

use super::{Fit, Frame, View, tokens::size};
use crate::egui;

const PRESETS: [f32; 7] = [0.25, 0.5, 0.667, 1.0, 1.5, 2.0, 4.0];

/// The zoom presets and Fit on Screen, in a menu from a zoom's field.
pub fn zoom_presets(response: &egui::Response, view: &mut View, align: egui::RectAlign) {
    egui::Popup::menu(response).align(align).show(|ui| {
        ui.set_min_width(120.0);
        for preset in PRESETS {
            if ui.add(egui::Button::new(format!("{:.1} %", preset * 100.0)).min_size(egui::vec2(0.0, size::ROW))).clicked() {
                view.zoom = preset;
            }
        }
        if ui.add(egui::Button::new("Fit on Screen").min_size(egui::vec2(0.0, size::ROW))).clicked() {
            view.fit = Some(Fit::Screen);
        }
    });
}

pub fn show(frame: &mut Frame, ui: &mut egui::Ui) {
    let p = frame.theme.palette();
    let font = egui::FontId::proportional(size::SMALL_TEXT);
    let bar = ui.max_rect();
    let mut items: Vec<String> = frame.status_items.iter().map(|i| i.text()).collect();
    if let Some(i) = frame.active {
        items.extend(frame.documents[i].document.status());
    }
    // The start screen's own, such as the version, at the right end.
    let home = frame.home.as_ref().filter(|_| frame.show_home);
    items.extend(home.map(|h| h.status()).unwrap_or_default());
    let idle = home.and_then(|h| h.idle()).map(str::to_string);
    let zoom = frame.active.map(|i| frame.documents[i].view.zoom);
    // From the right: the zoom, then the items, each a segment with a divider before it.
    let mut right = bar.right();
    let segment = |ui: &mut egui::Ui, text: &str, right: &mut f32| -> egui::Response {
        let galley = ui.painter().layout_no_wrap(text.to_string(), font.clone(), p.muted);
        let rect = egui::Rect::from_min_max(egui::pos2(*right - galley.size().x - 16.0, bar.top()), egui::pos2(*right, bar.bottom()));
        let response = ui.interact(rect, ui.id().with(("status", text)), egui::Sense::click());
        super::widgets::named(&response, egui::WidgetType::Label, true, text);
        if response.hovered() {
            ui.painter().rect_filled(rect, 0.0, p.hover);
        }
        ui.painter().galley(rect.left_center() + egui::vec2(8.0, -galley.size().y / 2.0), galley, if response.hovered() { p.text } else { p.muted });
        ui.painter().vline(rect.left(), rect.y_range(), egui::Stroke::new(1.0, p.divider));
        *right = rect.left();
        response
    };
    if let Some(zoom) = zoom {
        let response = segment(ui, &format!("{:.1} %", zoom * 100.0), &mut right);
        if let Some(i) = frame.active {
            zoom_presets(&response, &mut frame.documents[i].view, egui::RectAlign::TOP_END);
        }
    }
    for item in items.iter().rev() {
        segment(ui, item, &mut right);
    }
    // The hint, from the left.
    if let Some(hint) = frame.shown_hint.as_ref().or(idle.as_ref()) {
        let clip = egui::Rect::from_min_max(bar.min, egui::pos2(right, bar.bottom()));
        let drawn = ui.painter().with_clip_rect(clip).text(bar.left_center() + egui::vec2(8.0, 0.0), egui::Align2::LEFT_CENTER, hint, font, p.muted);
        let response = ui.interact(drawn.intersect(clip), ui.id().with("hint"), egui::Sense::hover());
        super::widgets::named(&response, egui::WidgetType::Label, true, hint);
    }
}
