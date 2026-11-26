//! The rail: its top items switch the side panel between the registered views, and clicking the active one
//! hides it; its bottom items open popup menus of commands beside the rail.

use super::{Context, Frame, tokens::size, widgets};
use crate::egui;

pub fn show(frame: &mut Frame, ui: &mut egui::Ui) {
    let p = frame.theme.palette();
    let full = ui.max_rect();
    ui.vertical_centered(|ui| {
        ui.spacing_mut().item_spacing.y = 2.0;
        ui.add_space(4.0);
        let mut chosen = None;
        let mut hint = None;
        // On the start screen there is no scene for them to show, so they wait, saying so.
        let home = frame.show_home;
        for (n, view) in frame.views.iter().enumerate() {
            let active = !home && frame.layout.side.open && !frame.layout.hidden && frame.side_index() == n;
            let (rect, response) = ui.allocate_exact_size(egui::vec2(size::TOOL_BUTTON, size::TOOL_BUTTON), if home { egui::Sense::hover() } else { egui::Sense::click() });
            response.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::SelectableLabel, !home, active, view.title()));
            if home {
                widgets::icon_glyph(ui.painter(), rect.center(), view.icon(), size::ICON, p.dim);
                response.on_hover_text(format!("{} · Open a folder to start a scene.", view.title()));
                continue;
            }
            if response.hovered() {
                ui.painter().rect_filled(rect, 3.0, p.hover);
            }
            if active {
                let bar = egui::Rect::from_min_max(egui::pos2(full.left(), rect.top() + 4.0), egui::pos2(full.left() + 2.0, rect.bottom() - 4.0));
                ui.painter().rect_filled(bar, 0.0, p.accent);
            }
            widgets::icon_glyph(ui.painter(), rect.center(), view.icon(), size::ICON, if active || response.hovered() { p.bright } else { p.muted });
            // Its name, with the shortcut that shows it, as VS Code's activity bar does.
            let tip = match frame.registry.shortcut(&format!("view.show.{}", view.id())) {
                Some(shortcut) => format!("{} ({})", view.title(), shortcut.label()),
                None => view.title().to_string(),
            };
            let response = response.on_hover_text(tip);
            if response.hovered() {
                hint = Some(view.title().to_string());
            }
            if response.clicked() {
                chosen = Some(n);
            }
        }
        if hint.is_some() {
            frame.hint = hint;
        }
        if let Some(n) = chosen {
            if frame.layout.side.open && !frame.layout.hidden && frame.side_index() == n {
                frame.layout.side.open = false;
            } else {
                frame.layout.side.open = true;
                frame.layout.hidden = false;
                frame.layout.side.view = frame.views[n].id().to_string();
            }
        }
    });
    // The bottom items, from the foot up.
    let mut run = None;
    let mut hint = None;
    let count = frame.popups.len();
    for (k, popup) in frame.popups.iter().enumerate() {
        let center = egui::pos2(full.center().x, full.bottom() - 4.0 - size::TOOL_BUTTON / 2.0 - (count - 1 - k) as f32 * (size::TOOL_BUTTON + 2.0));
        let rect = egui::Rect::from_center_size(center, egui::vec2(size::TOOL_BUTTON, size::TOOL_BUTTON));
        let response = ui.interact(rect, ui.id().with(("rail popup", popup.id)), egui::Sense::click());
        widgets::named(&response, egui::WidgetType::Button, true, popup.title);
        let open = egui::Popup::is_id_open(ui.ctx(), response.id.with("popup"));
        if open || response.hovered() {
            ui.painter().rect_filled(rect, 3.0, p.hover);
        }
        widgets::icon_glyph(ui.painter(), rect.center(), popup.icon, size::ICON, if open || response.hovered() { p.bright } else { p.muted });
        if response.hovered() {
            hint = Some(popup.title.to_string());
        }
        let response = response.on_hover_text(popup.title);
        egui::Popup::menu(&response).align(egui::RectAlign::RIGHT_END).gap(2.0).show(|ui| {
            ui.set_min_width(size::MENU_MIN_WIDTH + 40.0);
            if let Some(note) = &popup.note {
                ui.label(egui::RichText::new(note).color(p.muted));
                ui.separator();
            }
            let mut last_group = None;
            let mut submenus: Vec<&'static str> = Vec::new();
            for id in &popup.commands {
                let Some(command) = frame.registry.get(id) else { continue };
                if last_group.is_some() && last_group != Some(command.group) {
                    ui.separator();
                }
                last_group = Some(command.group);
                // A submenu, such as Theme, shows what it is set to, and its choices beside it.
                if let Some(sub) = command.submenu {
                    if submenus.contains(&sub) {
                        continue;
                    }
                    submenus.push(sub);
                    let inner: Vec<_> = popup.commands.iter().filter_map(|c| frame.registry.get(c)).filter(|c| c.submenu == Some(sub)).cloned().collect();
                    let value = inner.iter().find(|c| frame.checked(c.id) == Some(true)).map(|c| c.label).unwrap_or("");
                    egui::containers::menu::SubMenuButton::from_button(widgets::submenu_button(sub, widgets::Lead::Nothing, value, &p)).ui(ui, |ui| {
                        ui.set_min_width(140.0);
                        for c in &inner {
                            let lead = widgets::Lead::Check(frame.checked(c.id) == Some(true));
                            if widgets::menu_item(ui, c.label, lead, "", c.available, &p).clicked() {
                                run = Some(c.id);
                            }
                        }
                    });
                    continue;
                }
                let shortcut = frame.registry.shortcut(id).map(|s| s.label()).unwrap_or_default();
                let lead = match (frame.checked(id), command.icon) {
                    (Some(on), _) => widgets::Lead::Check(on),
                    (None, Some(icon)) => widgets::Lead::Icon(icon),
                    (None, None) => widgets::Lead::Nothing,
                };
                let why = frame.unavailable(command);
                let item = widgets::menu_item(ui, command.label, lead, &shortcut, why.is_none(), &p);
                if let Some(why) = why {
                    item.on_disabled_hover_text(why);
                } else if item.clicked() {
                    run = Some(command.id);
                }
            }
        });
    }
    if hint.is_some() {
        frame.hint = hint;
    }
    if let Some(id) = run {
        frame.run(id);
    }
}

/// The side panel: the active view, under its heading.
pub fn side_panel(frame: &mut Frame, ui: &mut egui::Ui) {
    let p = frame.theme.palette();
    let n = frame.side_index();
    let heading = widgets::side_heading(ui, frame.views[n].title(), &p);
    let mut commands = Vec::new();
    {
        let pointer = frame.pointer;
        let document = frame.active.map(|i| frame.documents[i].document.as_mut() as &mut dyn super::Document);
        let mut cx = Context { document, pointer, palette: p, commands: &mut commands, registry: &frame.registry };
        let view = &mut frame.views[n];
        // The view's own buttons, at the heading's right end.
        let mut actions = ui.new_child(egui::UiBuilder::new().max_rect(heading.shrink2(egui::vec2(4.0, 0.0))).layout(egui::Layout::right_to_left(egui::Align::Center)));
        view.actions(&mut actions, &mut cx);
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| view.ui(ui, &mut cx));
    }
    for c in commands {
        frame.run(c);
    }
}
