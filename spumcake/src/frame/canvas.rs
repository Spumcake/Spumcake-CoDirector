//! The canvas: rulers along the top and left, the canvas well, and the document's artboard on it, which the
//! frame's Hand and Zoom tools move and scale for every document alike.

use super::{Document, View, tokens::{Palette, size}};
use crate::egui;
use egui::{Align2, FontId, Pos2, Rect, Sense, Stroke, Vec2, pos2, vec2};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fit {
    /// The whole artboard in view.
    Screen,
    /// The canvas filled by the artboard.
    Fill,
}

const MARGIN: f32 = 24.0;
const STEP: f32 = 1.25;

fn fitted(view: &mut View, canvas: Rect, size: [u32; 2]) {
    let Some(fit) = view.fit.take() else { return };
    let w = (canvas.width() - 2.0 * MARGIN).max(1.0) / size[0].max(1) as f32;
    let h = (canvas.height() - 2.0 * MARGIN).max(1.0) / size[1].max(1) as f32;
    view.zoom = match fit {
        Fit::Screen => w.min(h),
        Fit::Fill => (canvas.width() / size[0].max(1) as f32).max(canvas.height() / size[1].max(1) as f32),
    };
    view.pan = Vec2::ZERO;
}

/// Scales about `at`, a point of the canvas, keeping it still.
fn zoom_about(view: &mut View, canvas: Rect, at: Pos2, factor: f32) {
    let new = (view.zoom * factor).clamp(0.02, 64.0);
    let center = canvas.center() + view.pan;
    let offset = at - center;
    view.pan += offset - offset * (new / view.zoom);
    view.zoom = new;
}

pub fn zoom_command(view: &mut View, id: &str, _size: [u32; 2]) {
    match id {
        "view.zoom_in" => view.zoom = (view.zoom * STEP).min(64.0),
        "view.zoom_out" => view.zoom = (view.zoom / STEP).max(0.02),
        "view.fit" => view.fit = Some(Fit::Screen),
        "view.actual_size" => {
            view.zoom = 1.0;
            view.pan = Vec2::ZERO;
        }
        _ => {}
    }
}

/// The Hand's and Zoom's settings in the options bar.
pub fn navigation_options(ui: &mut egui::Ui, view: &mut View, tool: &str, scroll_all: &mut bool, p: &Palette) {
    if tool == "hand" {
        ui.checkbox(scroll_all, "Scroll all documents");
        super::widgets::separator(ui, p);
    }
    if ui.add(egui::Button::new("100 %").min_size(vec2(0.0, size::CONTROL))).clicked() {
        view.zoom = 1.0;
        view.pan = Vec2::ZERO;
    }
    if ui.add(egui::Button::new("Fit Screen").min_size(vec2(0.0, size::CONTROL))).clicked() {
        view.fit = Some(Fit::Screen);
    }
    if ui.add(egui::Button::new("Fill Screen").min_size(vec2(0.0, size::CONTROL))).clicked() {
        view.fit = Some(Fit::Fill);
    }
}

fn ruler_step(zoom: f32) -> f32 {
    // A labelled tick about every 100 screen points, at 1, 2 or 5 times a power of ten document pixels.
    let raw = 100.0 / zoom;
    let power = 10f32.powf(raw.log10().floor());
    for m in [1.0, 2.0, 5.0, 10.0] {
        if m * power >= raw {
            return m * power;
        }
    }
    10.0 * power
}

fn rulers(ui: &egui::Ui, top: Rect, left: Rect, corner: Rect, origin: Pos2, zoom: f32, p: &Palette) {
    let painter = ui.painter();
    for r in [top, left, corner] {
        painter.rect_filled(r, 0.0, p.bar);
    }
    painter.hline(top.x_range(), top.bottom() - 0.5, Stroke::new(1.0, p.divider));
    painter.vline(left.right() - 0.5, left.y_range(), Stroke::new(1.0, p.divider));
    painter.hline(corner.x_range(), corner.bottom() - 0.5, Stroke::new(1.0, p.divider));
    painter.vline(corner.right() - 0.5, corner.y_range(), Stroke::new(1.0, p.divider));
    let step = ruler_step(zoom);
    let minor = step / 10.0;
    let font = FontId::proportional(9.5);
    let tick = Stroke::new(1.0, p.dim);
    // Along the top.
    let first = ((top.left() - origin.x) / zoom / minor).floor() as i64;
    let last = ((top.right() - origin.x) / zoom / minor).ceil() as i64;
    for k in first..=last {
        let v = k as f32 * minor;
        let x = origin.x + v * zoom;
        if x < top.left() {
            continue;
        }
        let major = (k % 10) == 0;
        let len = if major { size::RULER } else if k % 5 == 0 { 6.0 } else { 3.0 };
        painter.vline(x.round() + 0.5, (top.bottom() - len)..=top.bottom(), tick);
        if major {
            painter.text(pos2(x + 2.0, top.top() + 1.0), Align2::LEFT_TOP, format!("{}", v.round() as i64), font.clone(), p.dim);
        }
    }
    // Down the left.
    let first = ((left.top() - origin.y) / zoom / minor).floor() as i64;
    let last = ((left.bottom() - origin.y) / zoom / minor).ceil() as i64;
    for k in first..=last {
        let v = k as f32 * minor;
        let y = origin.y + v * zoom;
        if y < left.top() {
            continue;
        }
        let major = (k % 10) == 0;
        let len = if major { size::RULER } else if k % 5 == 0 { 6.0 } else { 3.0 };
        painter.hline((left.right() - len)..=left.right(), y.round() + 0.5, tick);
        if major {
            let galley = painter.layout_no_wrap(format!("{}", v.round() as i64), font.clone(), p.dim);
            let at = pos2(left.left() + 2.0, y + 2.0 + galley.size().x);
            painter.add(egui::epaint::TextShape::new(at, galley, p.dim).with_angle(-std::f32::consts::FRAC_PI_2));
        }
    }
}

/// Draws rulers, the well and the artboard into `area`, moves the view with the Hand and Zoom tools, and
/// returns the pointer's place on the artboard in the document's pixels.
pub fn show(ui: &mut egui::Ui, area: Rect, document: &mut dyn Document, view: &mut View, tool: &str, p: &Palette) -> Option<Pos2> {
    let ruler = size::RULER;
    let corner = Rect::from_min_size(area.min, vec2(ruler, ruler));
    let top = Rect::from_min_max(pos2(area.left() + ruler, area.top()), pos2(area.right(), area.top() + ruler));
    let left = Rect::from_min_max(pos2(area.left(), area.top() + ruler), pos2(area.left() + ruler, area.bottom()));
    let canvas = Rect::from_min_max(pos2(area.left() + ruler, area.top() + ruler), area.max);
    let size = document.size();
    fitted(view, canvas, size);

    let response = ui.interact(canvas, ui.id().with("canvas"), Sense::click_and_drag());
    super::widgets::named(&response, egui::WidgetType::Other, true, "Canvas");
    // Asked before reading the input: the context is locked while `input` runs, and asking inside it deadlocks.
    let typing = ui.ctx().text_edit_focused();
    let (space, alt, ctrl, scroll, hover) =
        ui.input(|i| (i.key_down(egui::Key::Space) && !typing, i.modifiers.alt, i.modifiers.command, i.smooth_scroll_delta, i.pointer.hover_pos()));
    let hand = tool == "hand" || space;
    if response.hovered() {
        if hand {
            ui.ctx().set_cursor_icon(if response.dragged() { egui::CursorIcon::Grabbing } else { egui::CursorIcon::Grab });
        } else if tool == "zoom" {
            ui.ctx().set_cursor_icon(if alt { egui::CursorIcon::ZoomOut } else { egui::CursorIcon::ZoomIn });
        }
        if scroll != Vec2::ZERO {
            if ctrl {
                if let Some(at) = hover {
                    zoom_about(view, canvas, at, (scroll.y / 200.0).exp());
                }
            } else {
                view.pan += scroll;
            }
        }
    }
    if hand && response.dragged() {
        view.pan += response.drag_delta();
    }
    if tool == "zoom" && !space && response.clicked() && let Some(at) = response.interact_pointer_pos() {
        zoom_about(view, canvas, at, if alt { 1.0 / STEP } else { STEP });
    }

    let painter = ui.painter_at(canvas);
    painter.rect_filled(canvas, 0.0, p.well);
    let artboard_size = vec2(size[0] as f32, size[1] as f32) * view.zoom;
    let artboard = Rect::from_center_size(canvas.center() + view.pan, artboard_size);
    painter.rect_filled(artboard, 0.0, p.artboard);
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(artboard));
    child.set_clip_rect(artboard.intersect(canvas));
    document.canvas(&mut child, artboard, if space { "hand" } else { tool });
    painter.rect_stroke(artboard, 0.0, Stroke::new(1.0, egui::Color32::BLACK), egui::StrokeKind::Outside);

    rulers(ui, top, left, corner, artboard.min, view.zoom, p);

    hover.filter(|at| canvas.contains(*at)).map(|at| ((at - artboard.min) / view.zoom).to_pos2())
}
