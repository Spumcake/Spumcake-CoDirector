//! The menubar: the frame's menus and the active document's, every command with its shortcut, a check
//! where it has one, Alt with a menu's first letter to open it, the window's title, and its controls.

use super::{Frame, tokens::size, widgets};
use crate::egui;
use std::collections::BTreeMap;

#[derive(Default)]
pub struct State {
    /// Each menu button's id, from the last frame, so Alt and a letter can open it.
    ids: BTreeMap<&'static str, egui::Id>,
    /// What the window's title shows before the document's name, such as the scene's.
    pub title: String,
}

pub fn show(frame: &mut Frame, ui: &mut egui::Ui) {
    let p = frame.theme.palette();
    let kind = frame.kind();
    let bar_rect = ui.max_rect();
    ui.horizontal_centered(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        ui.spacing_mut().button_padding = egui::vec2(8.0, 0.0);
        // The app's mark.
        let (mark, _) = ui.allocate_exact_size(egui::vec2(size::RAIL, size::MENUBAR), egui::Sense::hover());
        ui.painter().rect_filled(egui::Rect::from_center_size(mark.center(), egui::vec2(14.0, 14.0)), 3.0, egui::Color32::from_rgb(0xE0, 0x5E, 0x6A));
        let mut run = None;
        egui::MenuBar::new().ui(ui, |ui| {
            for menu in frame.registry.menus(kind) {
                let commands: Vec<_> = frame.registry.menu(menu, kind).into_iter().cloned().collect();
                let (response, _) = egui::containers::menu::MenuButton::new(menu).ui(ui, |ui| {
                    ui.set_min_width(size::MENU_MIN_WIDTH);
                    let mut group = None;
                    let mut submenus: Vec<&'static str> = Vec::new();
                    for command in &commands {
                        if group.is_some() && group != Some(command.group) {
                            ui.separator();
                        }
                        group = Some(command.group);
                        if let Some(sub) = command.submenu {
                            if submenus.contains(&sub) {
                                continue;
                            }
                            submenus.push(sub);
                            let inner: Vec<_> = commands.iter().filter(|c| c.submenu == Some(sub)).collect();
                            // The arrow in Iconoir, since Inter has no ⏵.
                            let button = widgets::submenu_button(sub, widgets::Lead::Nothing, "", &p);
                            egui::containers::menu::SubMenuButton::from_button(button).ui(ui, |ui| {
                                ui.set_min_width(140.0);
                                for c in inner {
                                    if item(frame, ui, c) {
                                        run = Some(c.id);
                                    }
                                }
                            });
                            continue;
                        }
                        if item(frame, ui, command) {
                            run = Some(command.id);
                        }
                    }
                });
                // A menu of the menubar, told apart from a button of the same name, such as the rail's Help.
                ui.ctx().accesskit_node_builder(response.id, |node| node.set_role(egui::accesskit::Role::MenuItem));
                frame.menus.ids.insert(menu, response.id);
            }
        });
        if let Some(id) = run {
            frame.run(id);
        }
        // The window's controls, at the right.
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            for (icon, command, name) in [("xmark", "window.close", "Close"), ("square", "window.maximize", "Maximize"), ("minus", "window.minimize", "Minimize")] {
                let (rect, response) = ui.allocate_exact_size(egui::vec2(40.0, size::MENUBAR), egui::Sense::click());
                widgets::named(&response, egui::WidgetType::Button, true, name);
                let fill = if response.hovered() { if command == "window.close" { egui::Color32::from_rgb(0xC4, 0x2B, 0x1C) } else { p.hover } } else { egui::Color32::TRANSPARENT };
                ui.painter().rect_filled(rect, 0.0, fill);
                widgets::icon_glyph(ui.painter(), rect.center(), icon, 14.0, if response.hovered() { p.bright } else { p.muted });
                if response.clicked() {
                    frame.out.push(command);
                }
            }
            // The rest of the bar moves the window, and a double click maximizes it.
            let rest = ui.available_rect_before_wrap();
            let response = ui.interact(rest, ui.id().with("menubar drag"), egui::Sense::click_and_drag());
            if response.double_clicked() {
                frame.out.push("window.maximize");
            } else if response.drag_started() {
                frame.out.push("window.drag");
            }
        });
    });
    // The title, centred on the bar.
    let title = match frame.active {
        Some(i) if frame.menus.title.is_empty() => frame.documents[i].document.title(),
        Some(i) => format!("{} — {}", frame.menus.title, frame.documents[i].document.title()),
        None => "Spumcake for Desktop".to_string(),
    };
    ui.painter().text(bar_rect.center(), egui::Align2::CENTER_CENTER, title, egui::FontId::proportional(size::TEXT), p.muted);
}

/// One menu item: its label, check, shortcut, and whether it is available. Returns whether it was chosen.
fn item(frame: &mut Frame, ui: &mut egui::Ui, command: &super::Command) -> bool {
    let p = frame.theme.palette();
    let shortcut = frame.registry.shortcut(command.id).map(|s| s.label()).unwrap_or_default();
    let lead = frame.checked(command.id).map(widgets::Lead::Check).unwrap_or(widgets::Lead::Nothing);
    let why = frame.unavailable(command);
    let response = widgets::menu_item(ui, command.label, lead, &shortcut, why.is_none(), &p);
    if let Some(why) = why {
        response.on_disabled_hover_text(why);
        return false;
    }
    if response.hovered() {
        frame.hint = Some(command.label.to_string());
    }
    response.clicked()
}

/// Alt and a menu's first letter opens that menu.
pub fn alt_letters(frame: &mut Frame, ctx: &egui::Context) {
    let kind = frame.kind();
    for menu in frame.registry.menus(kind) {
        let Some(first) = menu.chars().next() else { continue };
        let Some(key) = egui::Key::from_name(&first.to_string()) else { continue };
        let pressed = ctx.input_mut(|i| i.consume_key(egui::Modifiers::ALT, key));
        if pressed && let Some(id) = frame.menus.ids.get(menu) {
            // A menu's popup is its button's id with "popup", as egui's own menus name it.
            egui::Popup::open_id(ctx, id.with("popup"));
            break;
        }
    }
}
