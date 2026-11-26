//! The start screen, with no scene open, as the shell reference draws it: Open Folder… and Open Scene…, the
//! recent scenes and folders at 24 points a row, and "What are we making?" over the composer, which waits
//! for the assistant.

use crate::egui;
use crate::frame::{Context, Home, LATER, tokens::size, widgets};
use crate::scene::{self, Request};
use crate::studio::{Recent, place};
use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;

pub struct StartScreen {
    scene: scene::Shared,
    recent: Rc<RefCell<Recent>>,
}

impl StartScreen {
    pub fn new(scene: scene::Shared, recent: Rc<RefCell<Recent>>) -> Self {
        Self { scene, recent }
    }

    /// A recent list: its heading in small muted capitals' weight, then a 24-point row a scene or folder,
    /// its name and, at the right, where it is.
    fn recent_rows(&self, ui: &mut egui::Ui, title: &str, paths: &[PathBuf], icon: &str, scene_file: bool, cx: &Context) {
        let p = cx.palette;
        let width = ui.available_width();
        let (head, _) = ui.allocate_exact_size(egui::vec2(width, 28.0), egui::Sense::hover());
        ui.painter().text(egui::pos2(head.left() + 12.0, head.bottom() - 4.0), egui::Align2::LEFT_BOTTOM, title, egui::FontId::proportional(size::SMALL_TEXT), p.muted);
        let response = ui.interact(head, ui.id().with(("recent heading", title)), egui::Sense::hover());
        widgets::named(&response, egui::WidgetType::Label, true, title);
        if paths.is_empty() {
            let (rect, _) = ui.allocate_exact_size(egui::vec2(width, size::PROPERTY_ROW), egui::Sense::hover());
            ui.painter().text(rect.left_center() + egui::vec2(12.0, 0.0), egui::Align2::LEFT_CENTER, "None yet.", egui::FontId::proportional(size::TEXT), p.dim);
            return;
        }
        for path in paths {
            let (rect, row) = ui.allocate_exact_size(egui::vec2(width, size::PROPERTY_ROW), egui::Sense::click());
            let name = if scene_file { path.file_stem() } else { path.file_name() }.map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            widgets::named(&row, egui::WidgetType::Button, true, &format!("{}: {name}", if scene_file { "Recent scene" } else { "Recent folder" }));
            if row.hovered() {
                ui.painter().rect_filled(rect, 0.0, p.hover);
            }
            widgets::icon_glyph(ui.painter(), rect.left_center() + egui::vec2(19.0, 0.0), icon, 14.0, p.muted);
            let name_galley = ui.painter().layout_no_wrap(name.clone(), egui::FontId::proportional(size::TEXT), p.text);
            let name_width = name_galley.size().x;
            ui.painter().galley(rect.left_center() + egui::vec2(34.0, -name_galley.size().y / 2.0), name_galley, p.text);
            let mut job = egui::text::LayoutJob::simple_singleline(place(path), egui::FontId::proportional(size::SMALL_TEXT), p.dim);
            job.wrap = egui::text::TextWrapping::truncate_at_width((rect.width() - 34.0 - name_width - 20.0).max(0.0));
            let galley = ui.painter().layout_job(job);
            ui.painter().galley(egui::pos2(rect.right() - 12.0 - galley.size().x, rect.center().y - galley.size().y / 2.0), galley, p.dim);
            let row = row.on_hover_text(path.display().to_string());
            if row.clicked() {
                self.scene.borrow_mut().requests.push(if scene_file { Request::OpenScene(path.clone()) } else { Request::OpenFolder(path.clone()) });
            }
        }
    }
}

/// The version as the start screen's status bar shows it: major and minor.
fn version() -> String {
    env!("CARGO_PKG_VERSION").split('.').take(2).collect::<Vec<_>>().join(".")
}

impl Home for StartScreen {
    fn reason(&self) -> &'static str {
        "Open a folder to start a scene."
    }
    fn status(&self) -> Vec<String> {
        vec![version()]
    }
    fn idle(&self) -> Option<&'static str> {
        Some("Ready")
    }
    fn ui(&mut self, ui: &mut egui::Ui, cx: &mut Context) {
        let p = cx.palette;
        let full = ui.max_rect();
        // The side: 240 points, opening at the top, then what was opened before.
        let side = egui::Rect::from_min_size(full.min, egui::vec2(240.0_f32.min(full.width() * 0.4), full.height()));
        ui.painter().rect_filled(side, 0.0, p.panel);
        ui.painter().vline(side.right() - 0.5, side.y_range(), egui::Stroke::new(1.0, p.divider));
        let mut left = ui.new_child(egui::UiBuilder::new().max_rect(side.shrink2(egui::vec2(0.0, 8.0))).layout(egui::Layout::top_down(egui::Align::Min)));
        left.spacing_mut().item_spacing.y = 0.0;
        // Each button with its shortcut at its right, from the registry, so a changed one shows.
        let shortcut = |id: &str| cx.registry.shortcut(id).map(|s| s.label()).unwrap_or_default();
        let (open_folder, open_scene) = (shortcut("file.open_folder"), shortcut("file.open_scene"));
        let button = |ui: &mut egui::Ui, icon: &str, text: &str, keys: &str, primary: bool| {
            let (glyph, font) = crate::frame::tokens::icon(icon, 14.0);
            let tint = if primary { egui::Color32::WHITE } else { p.text };
            let mut b = egui::Button::new((egui::RichText::new(glyph).font(font).color(tint), egui::RichText::new(text.to_string()).color(tint)))
                .shortcut_text(egui::RichText::new(keys.to_string()).size(size::SMALL_TEXT).color(tint.gamma_multiply(0.75)))
                .min_size(egui::vec2(side.width() - 16.0, 28.0));
            if primary {
                b = b.fill(p.accent);
            }
            ui.horizontal(|ui| {
                ui.add_space(8.0);
                ui.add(b)
            })
            .inner
        };
        if button(&mut left, "folder", "Open Folder…", &open_folder, true).clicked() {
            cx.commands.push("file.open_folder");
        }
        left.add_space(6.0);
        if button(&mut left, "page", "Open Scene…", &open_scene, false).clicked() {
            cx.commands.push("file.open_scene");
        }
        left.add_space(6.0);
        let recent = self.recent.borrow();
        let (scenes, folders) = (recent.scenes.clone(), recent.folders.clone());
        drop(recent);
        self.recent_rows(&mut left, "Recent scenes", &scenes, "page", true, cx);
        self.recent_rows(&mut left, "Recent folders", &folders, "folder", false, cx);

        // The main: 720 points wide, 160 from the top, what the assistant will be asked once it arrives.
        let main = egui::Rect::from_min_max(egui::pos2(side.right(), full.top()), full.max);
        let width = 720.0_f32.min(main.width() - 48.0).max(200.0);
        let left_x = main.center().x - width / 2.0;
        let painter = ui.painter_at(main);
        let heading = painter.text(egui::pos2(left_x, main.top() + 160.0), egui::Align2::LEFT_TOP, "What are we making?", egui::FontId::proportional(15.0), p.bright);
        widgets::named(&ui.interact(heading, ui.id().with("start heading"), egui::Sense::hover()), egui::WidgetType::Label, true, "What are we making?");
        // The composer, at 55 %, as the reference draws a control that waits.
        let fade = |c: egui::Color32| c.gamma_multiply(0.55);
        let composer = egui::Rect::from_min_size(egui::pos2(left_x, heading.bottom() + 10.0), egui::vec2(width, 100.0));
        painter.rect(composer, 3.0, fade(p.field), egui::Stroke::new(1.0, fade(p.line)), egui::StrokeKind::Inside);
        painter.text(composer.left_top() + egui::vec2(10.0, 8.0), egui::Align2::LEFT_TOP, "Describe a scene or a shot… drop references here", egui::FontId::proportional(13.0), fade(p.dim));
        let y = composer.bottom() - 16.0;
        let mut x = composer.left() + 16.0;
        for icon in ["plus", "at-sign", "slash"] {
            widgets::icon_glyph(&painter, egui::pos2(x, y), icon, 14.0, fade(p.muted));
            x += 26.0;
        }
        let (chevron, chevron_font) = crate::frame::tokens::icon("nav-arrow-down", 10.0);
        for (icon, label) in [(Some("folder"), "Folder"), (None, "Model"), (None, "Ask first")] {
            x += 6.0;
            if let Some(icon) = icon {
                widgets::icon_glyph(&painter, egui::pos2(x + 6.0, y), icon, 12.0, fade(p.muted));
                x += 16.0;
            }
            let text = painter.text(egui::pos2(x, y), egui::Align2::LEFT_CENTER, label, egui::FontId::proportional(11.5), fade(p.muted));
            painter.text(egui::pos2(text.right() + 4.0, y), egui::Align2::LEFT_CENTER, chevron.clone(), chevron_font.clone(), fade(p.muted));
            x = text.right() + 22.0;
        }
        let send = egui::Rect::from_center_size(egui::pos2(composer.right() - 16.0, y), egui::vec2(22.0, 22.0));
        painter.rect_filled(send, 3.0, fade(p.accent));
        widgets::icon_glyph(&painter, send.center(), "arrow-up", 14.0, fade(egui::Color32::WHITE));
        let response = ui.interact(composer, ui.id().with("start composer"), egui::Sense::hover());
        widgets::named(&response, egui::WidgetType::TextEdit, false, "Describe a scene or a shot");
        response.on_hover_text(LATER);
        let hint = painter.text(egui::pos2(left_x, composer.bottom() + 12.0), egui::Align2::LEFT_TOP, "The assistant arrives in a later version. Open a folder to start a scene.", egui::FontId::proportional(size::TEXT), p.dim);
        widgets::named(&ui.interact(hint, ui.id().with("start hint"), egui::Sense::hover()), egui::WidgetType::Label, true, "The assistant arrives in a later version. Open a folder to start a scene.");
    }
}
