//! The frame's few widgets, drawn from the tokens: bars, docked frames, icon and tool buttons, tabs, fields,
//! rows and section headers. Panels and documents draw with these too, so everything shares one look.

use super::tokens::{self, Palette, size};
use crate::egui;
use egui::{Align2, Color32, CornerRadius, Pos2, Rect, Response, Sense, Stroke, Ui, Vec2, pos2, vec2};

/// A bar: square, filled, no margin.
pub fn bar(fill: Color32) -> egui::Frame {
    egui::Frame::NONE.fill(fill)
}

/// A docked panel: square, filled, edged by a 1 px divider.
pub fn docked(fill: Color32, divider: Color32) -> egui::Frame {
    egui::Frame::NONE.fill(fill).stroke(Stroke::new(1.0, divider))
}

/// Names a painted widget for accessibility and for tests, as egui's own widgets are named.
pub fn named(response: &Response, kind: egui::WidgetType, enabled: bool, label: &str) {
    response.widget_info(|| egui::WidgetInfo::labeled(kind, enabled, label));
}

/// Names a painted tab: a tab, selected when it is the one shown.
pub fn named_tab(response: &Response, label: &str, selected: bool) {
    response.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::SelectableLabel, true, selected, label));
    response.ctx.accesskit_node_builder(response.id, |node| node.set_role(egui::accesskit::Role::Tab));
}

pub fn icon_glyph(painter: &egui::Painter, center: Pos2, icon: &str, points: f32, color: Color32) {
    let (glyph, font) = tokens::icon(icon, points);
    painter.text(center, Align2::CENTER_CENTER, glyph, font, color);
}

/// An icon and a label, such as the active tool's name in the options bar.
pub fn icon_label(ui: &mut Ui, icon: &str, label: &str, color: Color32) {
    let (rect, _) = ui.allocate_exact_size(vec2(size::ICON, size::ICON), Sense::hover());
    icon_glyph(ui.painter(), rect.center(), icon, size::ICON, color);
    ui.label(egui::RichText::new(label).color(color).strong());
}

/// A 1 px divider between groups in a bar.
pub fn separator(ui: &mut Ui, p: &Palette) {
    let (rect, _) = ui.allocate_exact_size(vec2(1.0, 20.0), Sense::hover());
    ui.painter().vline(rect.center().x, rect.y_range(), Stroke::new(1.0, p.line));
}

/// A horizontal 1 px rule, such as between the tool column's groups.
pub fn rule(ui: &mut Ui, width: f32, p: &Palette) {
    let (rect, _) = ui.allocate_exact_size(vec2(width, 9.0), Sense::hover());
    ui.painter().hline(rect.x_range(), rect.center().y, Stroke::new(1.0, p.line));
}

/// A read-only field, such as the zoom.
pub fn field(ui: &mut Ui, text: &str, width: f32, p: &Palette) -> Response {
    let (rect, response) = ui.allocate_exact_size(vec2(width, size::FIELD), Sense::click());
    named(&response, egui::WidgetType::Label, true, text);
    ui.painter().rect(rect, CornerRadius::same(size::RADIUS_CONTROL), p.field, Stroke::new(1.0, p.line), egui::StrokeKind::Inside);
    ui.painter().text(rect.left_center() + vec2(6.0, 0.0), Align2::LEFT_CENTER, text, egui::FontId::proportional(size::TEXT), p.text);
    response
}

/// The options bar's search field, which opens the command palette.
pub fn search_field(ui: &mut Ui, placeholder: &str, shortcut: &str, p: &Palette) -> Response {
    let (rect, response) = ui.allocate_exact_size(vec2(260.0, size::FIELD), Sense::click());
    let fill = if response.hovered() { p.bar2 } else { p.field };
    ui.painter().rect(rect, CornerRadius::same(size::RADIUS_CONTROL), fill, Stroke::new(1.0, p.line), egui::StrokeKind::Inside);
    icon_glyph(ui.painter(), rect.left_center() + vec2(12.0, 0.0), "search", 12.0, p.dim);
    ui.painter().text(rect.left_center() + vec2(24.0, 0.0), Align2::LEFT_CENTER, placeholder, egui::FontId::proportional(size::TEXT), p.dim);
    ui.painter().text(rect.right_center() - vec2(6.0, 0.0), Align2::RIGHT_CENTER, shortcut, egui::FontId::proportional(size::SMALL_TEXT), p.dim);
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// A 24 × 24 button with a 16 px icon, as in bars and panel headers.
pub fn icon_button(ui: &mut Ui, icon: &str, on: bool, p: &Palette) -> Response {
    let (rect, response) = ui.allocate_exact_size(vec2(size::ICON_BUTTON, size::ICON_BUTTON), Sense::click());
    named(&response, egui::WidgetType::Button, true, icon);
    let fill = if on { p.accent_dim } else if response.hovered() { p.hover } else { Color32::TRANSPARENT };
    ui.painter().rect_filled(rect, CornerRadius::same(size::RADIUS_CONTROL), fill);
    let color = if on || response.hovered() { p.bright } else { p.muted };
    icon_glyph(ui.painter(), rect.center(), icon, size::ICON, color);
    response
}

/// A tool column button: 28 × 28 with an 18 px icon, filled with the accent when active.
pub fn tool_button(ui: &mut Ui, icon: &str, active: bool, available: bool, p: &Palette) -> Response {
    let sense = if available { Sense::click() } else { Sense::hover() };
    let (rect, response) = ui.allocate_exact_size(vec2(size::TOOL_BUTTON, size::TOOL_BUTTON), sense);
    let response = if available { response } else { ui.interact(rect, response.id, Sense::hover()) };
    let fill = if active { p.accent } else if response.hovered() && available { p.hover } else { Color32::TRANSPARENT };
    ui.painter().rect_filled(rect, CornerRadius::same(size::RADIUS_CONTROL), fill);
    let color = if active { Color32::WHITE } else if available { p.text } else { p.dim };
    icon_glyph(ui.painter(), rect.center(), icon, size::TOOL_ICON, color);
    if available { response } else { response.on_hover_cursor(egui::CursorIcon::NotAllowed) }
}

/// A panel group's tab row, 24 high: text tabs, the active one in the panel's fill with bright text.
pub fn panel_tabs(ui: &mut Ui, titles: &[&str], active: usize, p: &Palette) -> Vec<Response> {
    let (strip, _) = ui.allocate_exact_size(vec2(ui.available_width(), size::PANEL_TABS), Sense::hover());
    ui.painter().rect_filled(strip, 0.0, p.bar);
    ui.painter().hline(strip.x_range(), strip.bottom() - 0.5, Stroke::new(1.0, p.divider));
    let mut x = strip.left();
    let mut responses = Vec::new();
    for (n, title) in titles.iter().enumerate() {
        let galley = ui.painter().layout_no_wrap(title.to_string(), egui::FontId::proportional(11.5), p.text);
        let rect = Rect::from_min_size(pos2(x, strip.top()), vec2(galley.size().x + 20.0, size::PANEL_TABS - 1.0));
        let response = ui.interact(rect, ui.id().with(("panel tab", title)), Sense::click_and_drag());
        named_tab(&response, title, n == active);
        if n == active {
            ui.painter().rect_filled(rect, 0.0, p.panel);
        }
        let color = if n == active { p.bright } else { p.muted };
        ui.painter().text(rect.left_center() + vec2(10.0, 0.0), Align2::LEFT_CENTER, *title, egui::FontId::proportional(11.5), color);
        ui.painter().vline(rect.right(), rect.y_range(), Stroke::new(1.0, p.divider));
        x = rect.right() + 1.0;
        responses.push(response);
    }
    responses
}

/// What a document tab shows.
pub struct TabLook {
    pub icon: &'static str,
    pub title: String,
    pub dirty: bool,
    pub active: bool,
    /// Whether its group is the focused one; the other group's active tab is muted, as the reference draws it.
    pub focused: bool,
    pub closable: bool,
}

/// A document tab's width for its title, between 80 and 240.
pub fn document_tab_width(ui: &Ui, title: &str) -> f32 {
    let galley = ui.painter().layout_no_wrap(title.to_string(), egui::FontId::proportional(size::TEXT), Color32::WHITE);
    (galley.size().x + 10.0 + 18.0 + 6.0 + 22.0).clamp(80.0, 240.0)
}

/// A document tab, 26 high, from `min`: its icon and title, and its × or, while unsaved and not hovered, a dot.
/// Returns the tab, which clicks, middle-clicks and drags, and its ×, when it has one.
pub fn document_tab(ui: &mut Ui, min: Pos2, look: &TabLook, id: egui::Id, p: &Palette) -> (Response, Option<Response>) {
    let font = egui::FontId::proportional(size::TEXT);
    let rect = Rect::from_min_size(min, vec2(document_tab_width(ui, &look.title), size::DOCUMENT_TABS - 1.0));
    let response = ui.interact(rect, id, Sense::click_and_drag());
    named_tab(&response, &look.title, look.active);
    let fill = if look.active { p.well } else { p.bar };
    ui.painter().rect_filled(rect, 0.0, fill);
    ui.painter().vline(rect.right(), rect.y_range(), Stroke::new(1.0, p.divider));
    let color = if look.active && look.focused { p.bright } else { p.muted };
    icon_glyph(ui.painter(), rect.left_center() + vec2(16.0, 0.0), look.icon, 12.0, color);
    // A title too long for the tab ends in an ellipsis.
    let text_rect = Rect::from_min_max(rect.left_top() + vec2(28.0, 0.0), rect.right_bottom() - vec2(24.0, 0.0));
    let mut job = egui::text::LayoutJob::simple_singleline(look.title.clone(), font, color);
    job.wrap = egui::text::TextWrapping::truncate_at_width(text_rect.width().max(0.0));
    let galley = ui.painter().layout_job(job);
    ui.painter().galley(pos2(text_rect.left(), text_rect.center().y - galley.size().y / 2.0), galley, color);
    let mark = rect.right_center() - vec2(13.0, 0.0);
    if !look.closable {
        // The master timeline is the scene's, and closes with it; its tab shows only whether it is saved.
        if look.dirty {
            ui.painter().circle_filled(mark, 3.0, p.muted);
        }
        return (response.on_hover_text(&look.title), None);
    }
    let cross = ui.interact(Rect::from_center_size(mark, vec2(16.0, 16.0)), id.with("close"), Sense::click());
    named(&cross, egui::WidgetType::Button, true, "Close");
    if cross.hovered() {
        ui.painter().rect_filled(cross.rect, 2.0, p.hover);
    }
    if look.dirty && !response.hovered() && !cross.hovered() {
        ui.painter().circle_filled(mark, 3.0, p.muted);
    } else if look.active || response.hovered() || cross.hovered() {
        icon_glyph(ui.painter(), mark, "xmark", 10.0, if cross.hovered() { p.bright } else { p.muted });
    }
    let cross = cross.on_hover_text("Close");
    (response.on_hover_text(&look.title), Some(cross))
}

/// A section header, 22 high, which folds its rows away when clicked; returns whether it is open.
pub fn section(ui: &mut Ui, title: &str, p: &Palette) -> bool {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), size::ROW), Sense::hover());
    let id = ui.id().with(("section", title));
    let response = ui.interact(rect, id, Sense::click());
    // Asked before the data's lock is taken, since asking inside it deadlocks.
    let clicked = response.clicked();
    let open = ui.data_mut(|d| {
        let open = d.get_temp_mut_or(id, true);
        if clicked {
            *open = !*open;
        }
        *open
    });
    response.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::CollapsingHeader, true, open, title));
    ui.painter().rect_filled(rect, 0.0, if response.hovered() { p.hover } else { p.section });
    ui.painter().hline(rect.x_range(), rect.top() + 0.5, Stroke::new(1.0, p.divider));
    icon_glyph(ui.painter(), rect.left_center() + vec2(12.0, 0.0), if open { "nav-arrow-down" } else { "nav-arrow-right" }, 12.0, p.muted);
    ui.painter().text(rect.left_center() + vec2(22.0, 0.0), Align2::LEFT_CENTER, title, egui::FontId::proportional(size::TEXT), p.text);
    open
}

/// A property row, 24 high: a 72 px muted label and a read-only field.
pub fn property_row(ui: &mut Ui, label: &str, value: &str, dim: bool, p: &Palette) {
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), size::PROPERTY_ROW), Sense::hover());
    named(&response, egui::WidgetType::Label, true, &format!("{label}: {value}"));
    ui.painter().text(rect.left_center() + vec2(8.0, 0.0), Align2::LEFT_CENTER, label, egui::FontId::proportional(size::TEXT), p.muted);
    let field = Rect::from_min_max(pos2(rect.left() + 86.0, rect.center().y - 10.0), pos2(rect.right() - 8.0, rect.center().y + 10.0));
    ui.painter().rect(field, CornerRadius::same(size::RADIUS_CONTROL), p.field, Stroke::new(1.0, p.line), egui::StrokeKind::Inside);
    let color = if dim { p.dim } else { p.text };
    ui.painter().with_clip_rect(field.shrink(2.0)).text(field.left_center() + vec2(6.0, 0.0), Align2::LEFT_CENTER, value, egui::FontId::proportional(size::TEXT), color);
}

/// A property row with two half fields, such as a size's width and height, or the pointer's X and Y, with
/// what stands between them, such as ×.
pub fn property_pair(ui: &mut Ui, label: &str, first: &str, between: &str, second: &str, p: &Palette) {
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), size::PROPERTY_ROW), Sense::hover());
    named(&response, egui::WidgetType::Label, true, &format!("{label}: {first} {between} {second}"));
    let font = egui::FontId::proportional(size::TEXT);
    ui.painter().text(rect.left_center() + vec2(8.0, 0.0), Align2::LEFT_CENTER, label, font.clone(), p.muted);
    let gap = if between.is_empty() { 6.0 } else { 16.0 };
    let left = rect.left() + 86.0;
    let width = ((rect.right() - 8.0 - left - gap) / 2.0).max(0.0);
    for (k, text) in [first, second].into_iter().enumerate() {
        let x = left + k as f32 * (width + gap);
        let field = Rect::from_min_max(pos2(x, rect.center().y - 10.0), pos2(x + width, rect.center().y + 10.0));
        ui.painter().rect(field, CornerRadius::same(size::RADIUS_CONTROL), p.field, Stroke::new(1.0, p.line), egui::StrokeKind::Inside);
        ui.painter().with_clip_rect(field.shrink(2.0)).text(field.left_center() + vec2(6.0, 0.0), Align2::LEFT_CENTER, text, font.clone(), p.text);
    }
    if !between.is_empty() {
        ui.painter().text(pos2(left + width + gap / 2.0, rect.center().y), Align2::CENTER_CENTER, between, font, p.dim);
    }
}

/// One muted line, as an empty state says what is missing.
pub fn muted_line(ui: &mut Ui, text: &str, p: &Palette) {
    ui.add_space(8.0);
    ui.horizontal(|ui| {
        ui.add_space(8.0);
        ui.label(egui::RichText::new(text).color(p.dim));
    });
}

/// A list row, 22 high, with an indent, an icon and a name; selected rows take the accent.
pub fn list_row(ui: &mut Ui, id: egui::Id, indent: f32, disclosure: Option<bool>, icon: &str, name: &str, selected: bool, p: &Palette) -> Option<Response> {
    let rect = ui.allocate_space(vec2(ui.available_width(), size::ROW)).1;
    // Only the rows in view are widgets and are drawn, so a folder of thousands costs what a screenful does.
    if !ui.is_rect_visible(rect) {
        return None;
    }
    let response = ui.interact(rect, id, Sense::click());
    named(&response, egui::WidgetType::SelectableLabel, true, name);
    if selected {
        ui.painter().rect_filled(rect, 0.0, p.accent_dim);
    } else if response.hovered() {
        ui.painter().rect_filled(rect, 0.0, p.hover);
    }
    let mut x = rect.left() + 6.0 + indent;
    if let Some(open) = disclosure {
        icon_glyph(ui.painter(), pos2(x + 6.0, rect.center().y), if open { "nav-arrow-down" } else { "nav-arrow-right" }, 10.0, p.muted);
    }
    x += 12.0;
    icon_glyph(ui.painter(), pos2(x + 8.0, rect.center().y), icon, 14.0, p.muted);
    x += 22.0;
    // A name too long for the row ends in an ellipsis, as VS Code's do.
    let mut job = egui::text::LayoutJob::simple_singleline(name.to_string(), egui::FontId::proportional(size::TEXT), p.text);
    job.wrap = egui::text::TextWrapping::truncate_at_width((rect.right() - x - 4.0).max(0.0));
    let galley = ui.painter().layout_job(job);
    ui.painter().galley(pos2(x, rect.center().y - galley.size().y / 2.0), galley, p.text);
    Some(response)
}

/// What a menu item shows in its leading column, which every item in a menu keeps so their labels start together.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lead<'a> {
    Nothing,
    Check(bool),
    Icon(&'a str),
}

/// The leading column's width.
const MENU_LEAD: f32 = 18.0;

fn lead_atom(lead: Lead, p: &Palette) -> egui::Atom<'static> {
    use egui::AtomExt as _;
    let text = match lead {
        Lead::Check(true) => egui::RichText::new("✓").size(size::TEXT).color(p.text),
        Lead::Icon(name) => {
            let (glyph, font) = tokens::icon(name, 14.0);
            egui::RichText::new(glyph).font(font).color(p.muted)
        }
        _ => egui::RichText::new(""),
    };
    text.atom_size(vec2(MENU_LEAD, size::TEXT))
}

/// A menu item: its leading column, its label, and its shortcut on the right.
pub fn menu_item(ui: &mut Ui, label: &str, lead: Lead, shortcut: &str, available: bool, p: &Palette) -> Response {
    let button = egui::Button::new((lead_atom(lead, p), label.to_string())).shortcut_text(egui::RichText::new(shortcut).color(p.dim)).min_size(vec2(0.0, size::ROW));
    let response = ui.add_enabled(available, button);
    // Named by its label and shortcut, as egui names its own menu buttons, and as a check where it is one.
    let name = if shortcut.is_empty() { label.to_string() } else { format!("{label} {shortcut}") };
    response.widget_info(|| match lead {
        Lead::Check(on) => egui::WidgetInfo::selected(egui::WidgetType::Checkbox, available, on, &name),
        _ => egui::WidgetInfo::labeled(egui::WidgetType::Button, available, &name),
    });
    response
}

/// A submenu's button: its leading column, its label, and on the right what it is set to and an arrow.
pub fn submenu_button(label: &str, lead: Lead, value: &str, p: &Palette) -> egui::Button<'static> {
    let (arrow, font) = tokens::icon("nav-arrow-right", 12.0);
    let right = (egui::RichText::new(value.to_string()).color(p.dim), egui::RichText::new(arrow).font(font).color(p.dim));
    egui::Button::new((lead_atom(lead, p), label.to_string())).right_text(right).min_size(vec2(0.0, size::ROW))
}

/// A small heading in capitals, as the side panel's title.
pub fn side_heading(ui: &mut Ui, title: &str, p: &Palette) -> Rect {
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), size::PANEL_TABS), Sense::hover());
    named(&response, egui::WidgetType::Label, true, &title.to_uppercase());
    ui.painter().rect_filled(rect, 0.0, p.bar);
    ui.painter().hline(rect.x_range(), rect.bottom() - 0.5, Stroke::new(1.0, p.divider));
    ui.painter().text(rect.left_center() + vec2(8.0, 0.0), Align2::LEFT_CENTER, title.to_uppercase(), egui::FontId::proportional(size::SMALL_TEXT), p.muted);
    rect
}

pub const ZERO: Vec2 = Vec2::ZERO;
