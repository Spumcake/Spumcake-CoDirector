//! The docks: each a column, or for the bottom dock a row, of panel groups, drawn from the layout; collapsed,
//! a 32 px strip of its panels' icons whose panel opens beside it; the 4 px grips on every dock edge and group
//! divider; and dragging a panel's tab onto a group, a group's edge or another dock.

use super::layout::{self, Drop, Group};
use super::{Context, Dock, Document, Frame, tokens::size, widgets};
use crate::egui;
use egui::{Pos2, Rect, Sense, Stroke, pos2, vec2};

/// What a grip resizes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Grip {
    Side,
    Dock(Dock),
    /// The divider after this group.
    Divider(Dock, usize),
    /// The divider between the document area's two groups.
    Split,
}

/// A grip being dragged: where the press began, and the sizes it changes as they were then. Sizes follow the
/// pointer's distance from the press, not each frame's movement, so a press that arrives in the same frame
/// as the pointer's move to it does not jump.
#[derive(Clone, Copy, Debug)]
pub(super) struct GripDrag {
    grip: Grip,
    origin: Pos2,
    size: f32,
    next: f32,
}

/// A drawn group, for dropping a dragged panel on it.
#[derive(Clone, Copy, Debug)]
pub(super) struct Drawn {
    pub dock: Dock,
    pub group: usize,
    pub rect: Rect,
}

/// A panel's tab being dragged.
#[derive(Clone, Debug)]
pub(super) struct PanelDrag {
    pub panel: String,
    pub title: &'static str,
}

/// The width of a collapsed dock's strip.
pub const STRIP: f32 = 32.0;
const GRIP: f32 = 4.0;
/// The canvas keeps at least this much beside the docks.
const CENTRAL_MIN: f32 = 320.0;

/// A dock's name in the accessible names of its buttons, so the three Collapse dock buttons are told apart.
fn word(dock: Dock) -> &'static str {
    match dock {
        Dock::Left => "left",
        Dock::Right => "right",
        Dock::Bottom => "bottom",
    }
}

fn capital(word: &str) -> String {
    let mut c = word.chars();
    c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
}

fn horizontal(dock: Dock) -> bool {
    dock == Dock::Bottom
}

fn collapse_icon(dock: Dock, collapse: bool) -> &'static str {
    match (dock, collapse) {
        (Dock::Left, true) | (Dock::Right, false) => "sidebar-collapse",
        (Dock::Left, false) | (Dock::Right, true) => "sidebar-expand",
        (Dock::Bottom, true) => "align-bottom-box",
        (Dock::Bottom, false) => "align-top-box",
    }
}

/// The size a dock is drawn at: its own, but never so large the canvas loses its least width or height.
fn drawn_size(frame: &Frame, ui: &egui::Ui, dock: Dock) -> f32 {
    let d = frame.layout.dock(dock);
    if d.collapsed {
        return STRIP;
    }
    let others = |other: Dock| {
        let o = frame.layout.dock(other);
        if o.is_empty() || frame.layout.hidden { 0.0 } else if o.collapsed { STRIP } else { o.size }
    };
    match dock {
        Dock::Bottom => d.size.clamp(layout::BOTTOM_MIN, (ui.available_height() - 200.0).max(layout::BOTTOM_MIN)),
        Dock::Left => d.size.clamp(layout::SIDE_DOCK_MIN, (ui.available_width() - others(Dock::Right) - size::TOOL_COLUMN - CENTRAL_MIN).max(layout::SIDE_DOCK_MIN)),
        Dock::Right => d.size.clamp(layout::SIDE_DOCK_MIN, (ui.available_width() - size::TOOL_COLUMN - CENTRAL_MIN).max(layout::SIDE_DOCK_MIN)),
    }
}

/// Draws one dock, returning where it was drawn.
pub(super) fn show(frame: &mut Frame, ui: &mut egui::Ui, dock: Dock) -> Option<Rect> {
    if frame.layout.hidden || frame.layout.dock(dock).is_empty() {
        return None;
    }
    let p = frame.theme.palette();
    let extent = drawn_size(frame, ui, dock);
    let collapsed = frame.layout.dock(dock).collapsed;
    let panel = match dock {
        Dock::Left => egui::Panel::left("left dock"),
        Dock::Right => egui::Panel::right("right dock"),
        Dock::Bottom => egui::Panel::bottom("bottom dock"),
    }
    .exact_size(extent)
    .resizable(false)
    .frame(widgets::docked(if collapsed { p.bar } else { p.panel }, p.divider));
    let shown = panel.show(ui, |ui| if collapsed { strip(frame, ui, dock) } else { groups(frame, ui, dock) });
    let rect = shown.response.rect;
    if !collapsed {
        let edge = match dock {
            Dock::Left => Rect::from_x_y_ranges(rect.right() - GRIP / 2.0..=rect.right() + GRIP / 2.0, rect.y_range()),
            Dock::Right => Rect::from_x_y_ranges(rect.left() - GRIP / 2.0..=rect.left() + GRIP / 2.0, rect.y_range()),
            Dock::Bottom => Rect::from_x_y_ranges(rect.x_range(), rect.top() - GRIP / 2.0..=rect.top() + GRIP / 2.0),
        };
        frame.grips.push((Grip::Dock(dock), edge));
    }
    Some(rect)
}

/// A collapsed dock: its panels' icons, the open one lit, and the button that expands it.
fn strip(frame: &mut Frame, ui: &mut egui::Ui, dock: Dock) {
    let p = frame.theme.palette();
    let ids = frame.layout.panels_in(dock);
    let layout = if horizontal(dock) { egui::Layout::left_to_right(egui::Align::Center) } else { egui::Layout::top_down(egui::Align::Center) };
    ui.with_layout(layout, |ui| {
        ui.spacing_mut().item_spacing = vec2(2.0, 2.0);
        ui.add_space(4.0);
        let expand = widgets::icon_button(ui, collapse_icon(dock, false), false, &p);
        widgets::named(&expand, egui::WidgetType::Button, true, &format!("Expand {} dock", word(dock)));
        if expand.on_hover_text("Expand dock").clicked() {
            frame.layout.dock_mut(dock).collapsed = false;
            frame.flyout = None;
        }
        for id in &ids {
            let Some(n) = frame.panel_index(id) else { continue };
            let was_open = frame.flyout.as_ref().is_some_and(|(d, f)| *d == dock && f == id);
            let title = frame.panels[n].title();
            let button = widgets::icon_button(ui, frame.panels[n].icon(), was_open, &p);
            widgets::named(&button, egui::WidgetType::Button, true, title);
            let button = button.on_hover_text(title);
            if button.clicked() {
                frame.flyout = if was_open { None } else { Some((dock, id.clone())) };
            }
            // Where its panel opens beside the strip, decided after the click, so it opens this frame.
            if frame.flyout.as_ref().is_some_and(|(d, f)| *d == dock && f == id) {
                frame.flyout_anchor = Some(button.rect);
            }
        }
    });
}

/// A collapsed dock's open panel, beside its strip, until the pointer is used elsewhere.
pub(super) fn flyout(frame: &mut Frame, ctx: &egui::Context) {
    let Some((dock, id)) = frame.flyout.clone() else { return };
    let (Some(anchor), Some(n)) = (frame.flyout_anchor.take(), frame.panel_index(&id)) else {
        frame.flyout = None;
        return;
    };
    let p = frame.theme.palette();
    let (width, height) = (260.0, 320.0);
    let at = match dock {
        Dock::Right => pos2(anchor.left() - 4.0 - width, anchor.top()),
        Dock::Left => pos2(anchor.right() + 4.0, anchor.top()),
        Dock::Bottom => pos2(anchor.left(), anchor.top() - 4.0 - height),
    };
    let area = egui::Area::new(egui::Id::new(("flyout", &id))).order(egui::Order::Foreground).fixed_pos(at).show(ctx, |ui| {
        egui::Frame::popup(ui.style()).fill(p.panel).inner_margin(egui::Margin::ZERO).show(ui, |ui| {
            ui.set_width(width);
            ui.set_min_height(height);
            let tabs = widgets::panel_tabs(ui, &[frame.panels[n].title()], 0, &p);
            let strip = tabs[0].rect.with_max_x(ui.max_rect().right());
            let mut end = ui.new_child(egui::UiBuilder::new().max_rect(strip.shrink2(vec2(4.0, 0.0))).layout(egui::Layout::right_to_left(egui::Align::Center)));
            let expand = widgets::icon_button(&mut end, collapse_icon(dock, false), false, &p);
            widgets::named(&expand, egui::WidgetType::Button, true, &format!("Expand {} dock from its panel", word(dock)));
            if expand.on_hover_text("Expand dock").clicked() {
                frame.layout.dock_mut(dock).collapsed = false;
                frame.flyout = None;
            }
            panel_body(frame, ui, n);
        });
    });
    // The pointer used elsewhere closes it; its own strip button toggles it.
    if area.response.clicked_elsewhere() && !anchor.contains(ctx.input(|i| i.pointer.interact_pos()).unwrap_or(Pos2::ZERO)) {
        frame.flyout = None;
    }
}

/// Draws a panel's body with what it is given each frame.
fn panel_body(frame: &mut Frame, ui: &mut egui::Ui, n: usize) {
    let p = frame.theme.palette();
    let mut commands = Vec::new();
    {
        let pointer = frame.pointer;
        let document = frame.focused_document_index().map(|i| frame.documents[i].document.as_mut() as &mut dyn Document);
        let mut cx = Context { document, pointer, palette: p, commands: &mut commands, registry: &frame.registry };
        frame.panels[n].ui(ui, &mut cx);
    }
    for c in commands {
        frame.run(c);
    }
}

/// A dock's groups, each its tabs over its active panel, with the 1 px line and grip between groups.
fn groups(frame: &mut Frame, ui: &mut egui::Ui, dock: Dock) {
    let p = frame.theme.palette();
    let full = ui.available_rect_before_wrap();
    let length = if horizontal(dock) { full.width() } else { full.height() };
    let sizes = frame.layout.group_sizes(dock, length);
    let mut at = if horizontal(dock) { full.left() } else { full.top() };
    for (g, extent) in sizes.iter().copied().enumerate() {
        let rect = if horizontal(dock) { Rect::from_x_y_ranges(at..=at + extent, full.y_range()) } else { Rect::from_x_y_ranges(full.x_range(), at..=at + extent) };
        at += extent;
        frame.drawn.push(Drawn { dock, group: g, rect });
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect).layout(egui::Layout::top_down(egui::Align::Min)));
        child.set_clip_rect(rect.intersect(ui.clip_rect()));
        group(frame, &mut child, dock, g);
        if g + 1 < sizes.len() {
            let line = if horizontal(dock) {
                ui.painter().vline(rect.right(), rect.y_range(), Stroke::new(1.0, p.divider));
                Rect::from_x_y_ranges(rect.right() - GRIP / 2.0..=rect.right() + GRIP / 2.0, rect.y_range())
            } else {
                ui.painter().hline(rect.x_range(), rect.bottom(), Stroke::new(1.0, p.divider));
                Rect::from_x_y_ranges(rect.x_range(), rect.bottom() - GRIP / 2.0..=rect.bottom() + GRIP / 2.0)
            };
            frame.grips.push((Grip::Divider(dock, g), line));
        }
    }
    ui.allocate_rect(full, Sense::hover());
}

/// One panel group: its tabs, which select and drag; Collapse dock on a dock's first group; the panel menu.
fn group(frame: &mut Frame, ui: &mut egui::Ui, dock: Dock, g: usize) {
    let p = frame.theme.palette();
    let Group { panels, active, .. } = frame.layout.dock(dock).groups[g].clone();
    let indices: Vec<usize> = panels.iter().filter_map(|id| frame.panel_index(id)).collect();
    if indices.is_empty() {
        return;
    }
    let titles: Vec<&str> = indices.iter().map(|&n| frame.panels[n].title()).collect();
    let active = active.min(indices.len() - 1);
    let tabs = widgets::panel_tabs(ui, &titles, active, &p);
    for (k, tab) in tabs.iter().enumerate() {
        if tab.clicked() {
            frame.layout.dock_mut(dock).groups[g].active = k;
        }
        if tab.drag_started() {
            frame.panel_drag = Some(PanelDrag { panel: panels[k].clone(), title: titles[k] });
        }
    }
    // The tab strip's right end.
    let strip = Rect::from_min_max(pos2(ui.max_rect().left(), tabs[0].rect.top()), pos2(ui.max_rect().right(), tabs[0].rect.bottom()));
    let mut end = ui.new_child(egui::UiBuilder::new().max_rect(strip.shrink2(vec2(2.0, 0.0))).layout(egui::Layout::right_to_left(egui::Align::Center)));
    end.spacing_mut().item_spacing.x = 0.0;
    let menu = widgets::icon_button(&mut end, "more-horiz", false, &p);
    widgets::named(&menu, egui::WidgetType::Button, true, "Panel menu");
    let menu = menu.on_hover_text("Panel menu");
    let panel = panels[active].clone();
    egui::Popup::menu(&menu).align(egui::RectAlign::BOTTOM_END).show(|ui| {
        ui.set_min_width(size::MENU_MIN_WIDTH);
        if widgets::menu_item(ui, "Close", widgets::Lead::Nothing, "", true, &p).clicked() {
            frame.layout.close(&panel);
        }
        if widgets::menu_item(ui, "Close Tab Group", widgets::Lead::Nothing, "", true, &p).clicked() {
            for id in &panels {
                frame.layout.close(id);
            }
        }
        ui.separator();
        for (to, name) in [(Dock::Left, "Move to Left Dock"), (Dock::Right, "Move to Right Dock"), (Dock::Bottom, "Move to Bottom Dock")] {
            if to != dock && widgets::menu_item(ui, name, widgets::Lead::Nothing, "", true, &p).clicked() {
                let end = frame.layout.dock(to).groups.len();
                frame.layout.place(&panel, Drop::NewGroup(to, end));
            }
        }
    });
    if g == 0 {
        let collapse = widgets::icon_button(&mut end, collapse_icon(dock, true), false, &p);
        widgets::named(&collapse, egui::WidgetType::Button, true, &format!("Collapse {} dock", word(dock)));
        if collapse.on_hover_text("Collapse dock").clicked() {
            frame.layout.dock_mut(dock).collapsed = true;
        }
    }
    panel_body(frame, ui, indices[active]);
}

/// The grips, registered after everything else so they win over the canvas beside them: 4 px, with a 1 px
/// accent line while hovered or dragged.
pub(super) fn grips(frame: &mut Frame, ui: &mut egui::Ui) {
    let p = frame.theme.palette();
    let grips = std::mem::take(&mut frame.grips);
    for (grip, rect) in grips {
        let id = ui.id().with(("grip", format!("{grip:?}")));
        let response = ui.interact(rect, id, Sense::drag());
        let across = match grip {
            Grip::Side | Grip::Split | Grip::Dock(Dock::Left | Dock::Right) => true,
            Grip::Divider(dock, _) => horizontal(dock),
            Grip::Dock(Dock::Bottom) => false,
        };
        let name = match grip {
            Grip::Side => "Side panel edge".to_string(),
            Grip::Dock(dock) => format!("{} dock edge", capital(word(dock))),
            Grip::Divider(dock, g) => format!("{} dock divider {}", capital(word(dock)), g + 1),
            Grip::Split => "Document groups divider".to_string(),
        };
        widgets::named(&response, egui::WidgetType::Other, true, &name);
        if response.hovered() || response.dragged() {
            ui.ctx().set_cursor_icon(if across { egui::CursorIcon::ResizeHorizontal } else { egui::CursorIcon::ResizeVertical });
            let c = rect.center();
            if across {
                ui.painter().vline(c.x, rect.y_range(), Stroke::new(1.0, p.accent));
            } else {
                ui.painter().hline(rect.x_range(), c.y, Stroke::new(1.0, p.accent));
            }
        }
        let r = frame.regions.clone();
        let window = ui.max_rect();
        let width = |rect: Option<Rect>| rect.map(|r| r.width()).unwrap_or(0.0);
        if response.drag_started() {
            let origin = ui.input(|i| i.pointer.press_origin()).unwrap_or(rect.center());
            let groups: Vec<Rect> = frame.drawn.iter().filter(|d| matches!(grip, Grip::Divider(dock, _) if d.dock == dock)).map(|d| d.rect).collect();
            let (size, next) = match grip {
                Grip::Side => (width(r.side_panel), 0.0),
                Grip::Dock(Dock::Left) => (width(r.left_dock), 0.0),
                Grip::Dock(Dock::Right) => (width(r.right_dock), 0.0),
                Grip::Dock(Dock::Bottom) => (r.bottom_dock.map(|b| b.height()).unwrap_or(0.0), 0.0),
                Grip::Split => (frame.split * r.document_area.width(), 0.0),
                Grip::Divider(dock, g) => match (groups.get(g), groups.get(g + 1)) {
                    (Some(a), Some(b)) if horizontal(dock) => (a.width(), b.width()),
                    (Some(a), Some(b)) => (a.height(), b.height()),
                    _ => (0.0, 0.0),
                },
            };
            frame.grip_drag = Some(GripDrag { grip, origin, size, next });
        }
        if response.drag_stopped() {
            frame.grip_drag = None;
        }
        let Some(start) = frame.grip_drag.filter(|g| g.grip == grip && response.dragged()) else { continue };
        let Some(at) = ui.input(|i| i.pointer.latest_pos()) else { continue };
        let delta = at - start.origin;
        // The width the side panel and the side docks may share, the canvas keeping its least.
        let room = window.width() - r.rail.width() - width(r.side_panel) - size::TOOL_COLUMN - CENTRAL_MIN;
        match grip {
            // From the size drawn, within what can be drawn, so an edge dragged too far stops where it is
            // drawn and the next drag moves it at once, and no dock takes room another keeps.
            Grip::Side => frame.layout.side.width = (start.size + delta.x).clamp(layout::SIDE_MIN, (window.width() / 3.0).min(room - width(r.left_dock) - width(r.right_dock) + width(r.side_panel)).max(layout::SIDE_MIN)),
            Grip::Dock(Dock::Left) => frame.layout.left.size = (start.size + delta.x).clamp(layout::SIDE_DOCK_MIN, (room - width(r.right_dock)).max(layout::SIDE_DOCK_MIN)),
            Grip::Dock(Dock::Right) => frame.layout.right.size = (start.size - delta.x).clamp(layout::SIDE_DOCK_MIN, (room - width(r.left_dock)).max(layout::SIDE_DOCK_MIN)),
            Grip::Dock(Dock::Bottom) => {
                frame.layout.bottom.size = (start.size - delta.y).clamp(layout::BOTTOM_MIN, (r.status_bar.top() - r.options_bar.bottom() - 200.0).max(layout::BOTTOM_MIN));
            }
            Grip::Split => {
                let area = r.document_area;
                frame.split = ((start.size + delta.x) / area.width().max(1.0)).clamp(0.2, 0.8);
            }
            Grip::Divider(dock, g) => {
                // The group before the divider takes what the one after gives, each keeping its least size.
                let (before, after) = (start.size, start.next);
                let d = if horizontal(dock) { delta.x } else { delta.y };
                let d = d.clamp(layout::GROUP_MIN - before, after - layout::GROUP_MIN);
                frame.layout.dock_mut(dock).groups[g].size = before + d;
                if let Some(next) = frame.layout.dock_mut(dock).groups.get_mut(g + 1)
                    && next.size > 0.0
                {
                    next.size = after - d;
                }
            }
        }
    }
}

/// Where a panel dragged to `at` would land, and the place to light.
fn drop_at(frame: &Frame, at: Pos2, zones: &[(Dock, Rect)]) -> Option<(Drop, Rect)> {
    for d in &frame.drawn {
        if !d.rect.contains(at) {
            continue;
        }
        // Near a group's edge across the dock, a new group there; elsewhere, a tab in it.
        let (lead, trail) = if horizontal(d.dock) { (d.rect.left(), d.rect.right()) } else { (d.rect.top(), d.rect.bottom()) };
        let along = if horizontal(d.dock) { at.x } else { at.y };
        let band = ((trail - lead) * 0.25).min(60.0);
        let half = |from: f32, to: f32| if horizontal(d.dock) { Rect::from_x_y_ranges(from..=to, d.rect.y_range()) } else { Rect::from_x_y_ranges(d.rect.x_range(), from..=to) };
        return Some(if along < lead + band {
            (Drop::NewGroup(d.dock, d.group), half(lead, lead + (trail - lead) / 2.0))
        } else if along > trail - band {
            (Drop::NewGroup(d.dock, d.group + 1), half(lead + (trail - lead) / 2.0, trail))
        } else {
            (Drop::Join(d.dock, d.group), d.rect)
        });
    }
    zones.iter().find(|(_, r)| r.contains(at)).map(|(dock, r)| (Drop::NewGroup(*dock, frame.layout.dock(*dock).groups.len()), *r))
}

/// While a panel's tab is dragged: the drop place lit, the tab under the pointer, docks that are empty or
/// collapsed offered along the canvas's edges, Esc to cancel, and the move on release.
pub(super) fn drag(frame: &mut Frame, ctx: &egui::Context) {
    let Some(dragging) = frame.panel_drag.clone() else { return };
    let p = frame.theme.palette();
    if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
        frame.panel_drag = None;
        return;
    }
    let canvas = frame.regions.canvas;
    let band = 48.0;
    let mut zones = Vec::new();
    for dock in [Dock::Left, Dock::Right, Dock::Bottom] {
        let d = frame.layout.dock(dock);
        if d.is_empty() || d.collapsed || frame.layout.hidden {
            let zone = match dock {
                Dock::Left => Rect::from_x_y_ranges(canvas.left()..=canvas.left() + band, canvas.y_range()),
                Dock::Right => Rect::from_x_y_ranges(canvas.right() - band..=canvas.right(), canvas.y_range()),
                Dock::Bottom => Rect::from_x_y_ranges(canvas.x_range(), canvas.bottom() - band..=canvas.bottom()),
            };
            zones.push((dock, zone));
        }
    }
    let (at, down) = ctx.input(|i| (i.pointer.latest_pos(), i.pointer.primary_down()));
    let target = at.and_then(|at| drop_at(frame, at, &zones));
    let painter = ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, egui::Id::new("panel drag")));
    for (_, zone) in &zones {
        painter.rect_stroke(*zone, 3.0, Stroke::new(1.0, p.accent.gamma_multiply(0.6)), egui::StrokeKind::Inside);
    }
    if let Some((_, lit)) = target {
        painter.rect_filled(lit, 0.0, p.accent.gamma_multiply(0.25));
        painter.rect_stroke(lit, 0.0, Stroke::new(2.0, p.accent), egui::StrokeKind::Inside);
    }
    if let Some(at) = at {
        let galley = painter.layout_no_wrap(dragging.title.to_string(), egui::FontId::proportional(11.5), p.bright);
        let tab = Rect::from_min_size(at + vec2(10.0, 8.0), galley.size() + vec2(20.0, 8.0));
        painter.rect_filled(tab, 3.0, p.panel);
        painter.rect_stroke(tab, 3.0, Stroke::new(1.0, p.accent), egui::StrokeKind::Inside);
        painter.galley(tab.min + vec2(10.0, 4.0), galley, p.bright);
    }
    ctx.set_cursor_icon(egui::CursorIcon::Grabbing);
    if !down {
        if let Some((drop, _)) = target {
            frame.layout.place(&dragging.panel, drop);
        }
        frame.panel_drag = None;
    }
}
