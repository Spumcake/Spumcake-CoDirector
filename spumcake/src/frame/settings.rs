//! Settings, from Ctrl+,: a category list at 24 points a row, Appearance (Theme and UI Scale) and Keyboard
//! Shortcuts, as VS Code's settings are kept. Changes apply at once and are kept by the app.

use super::{Frame, Theme, shortcuts, tokens::size, widgets};
use crate::egui;

#[derive(Default)]
pub struct State {
    page: Page,
    shortcuts: shortcuts::State,
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Page {
    #[default]
    Appearance,
    Shortcuts,
}

impl State {
    pub fn capturing(&self) -> bool {
        self.shortcuts.capturing()
    }
}

pub fn show(frame: &mut Frame, ctx: &egui::Context) {
    let Some(mut state) = frame.settings.take() else { return };
    let p = frame.theme.palette();
    let mut open = true;
    shortcuts::capture(frame, ctx, &mut state.shortcuts);
    if !state.capturing() && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
        open = false;
    }
    egui::Window::new("Settings")
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .fixed_size(egui::vec2(720.0, 460.0))
        .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
        .frame(egui::Frame::window(&ctx.global_style()).fill(p.panel))
        .show(ctx, |ui| {
            ui.horizontal_top(|ui| {
                // The categories.
                ui.vertical(|ui| {
                    ui.set_width(180.0);
                    ui.spacing_mut().item_spacing.y = 0.0;
                    for (page, name) in [(Page::Appearance, "Appearance"), (Page::Shortcuts, "Keyboard Shortcuts")] {
                        let (rect, row) = ui.allocate_exact_size(egui::vec2(180.0, size::PROPERTY_ROW), egui::Sense::click());
                        widgets::named_tab(&row, name, state.page == page);
                        if state.page == page {
                            ui.painter().rect_filled(rect, 3.0, p.accent_dim);
                        } else if row.hovered() {
                            ui.painter().rect_filled(rect, 3.0, p.hover);
                        }
                        ui.painter().text(rect.left_center() + egui::vec2(8.0, 0.0), egui::Align2::LEFT_CENTER, name, egui::FontId::proportional(size::TEXT), p.text);
                        if row.clicked() {
                            state.page = page;
                        }
                    }
                });
                ui.separator();
                ui.vertical(|ui| match state.page {
                    Page::Appearance => appearance(frame, ui),
                    Page::Shortcuts => shortcuts::body(frame, ui, &mut state.shortcuts, 380.0),
                });
            });
        });
    if open {
        frame.settings = Some(state);
    }
}

fn appearance(frame: &mut Frame, ui: &mut egui::Ui) {
    let p = frame.theme.palette();
    widgets::section(ui, "Appearance", &p);
    ui.add_space(6.0);
    egui::Grid::new("appearance").num_columns(2).spacing(egui::vec2(16.0, 8.0)).show(ui, |ui| {
        ui.label(egui::RichText::new("Theme").color(p.muted));
        let mut theme = frame.theme;
        egui::ComboBox::from_id_salt("settings theme").selected_text(theme.name()).show_ui(ui, |ui| {
            for t in [Theme::Dark, Theme::Light] {
                ui.selectable_value(&mut theme, t, t.name());
            }
        });
        if theme != frame.theme {
            frame.set_theme(theme);
        }
        ui.end_row();
        ui.label(egui::RichText::new("UI Scale").color(p.muted));
        let mut scale = frame.scale;
        egui::ComboBox::from_id_salt("settings scale").selected_text(format!("{:.0} %", scale * 100.0)).show_ui(ui, |ui| {
            for s in super::tokens::SCALES {
                ui.selectable_value(&mut scale, s, format!("{:.0} %", s * 100.0));
            }
        });
        if (scale - frame.scale).abs() > f32::EPSILON {
            frame.set_scale(scale);
        }
        ui.end_row();
    });
}
