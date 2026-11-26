//! The Keyboard Shortcuts dialog: every command with its shortcut. Click a row and press keys to change it;
//! a shortcut another command uses is named and not taken; Delete clears one; Esc stops.

use super::{Frame, Shortcut, tokens::size};
use crate::egui;

#[derive(Default)]
pub struct State {
    filter: String,
    /// The command whose shortcut the next key press sets.
    capturing: Option<&'static str>,
    /// What the last change said, such as a clash.
    message: Option<String>,
}

impl State {
    pub fn capturing(&self) -> bool {
        self.capturing.is_some()
    }
}

pub fn show(frame: &mut Frame, ctx: &egui::Context) {
    let Some(mut state) = frame.shortcuts.take() else { return };
    let p = frame.theme.palette();
    let mut open = true;
    capture(frame, ctx, &mut state);
    // Esc closes the dialog, unless a row is listening, where it stops listening.
    if state.capturing.is_none() && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
        open = false;
    }
    let window = egui::Window::new("Keyboard Shortcuts")
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .fixed_size(egui::vec2(560.0, 420.0))
        .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
        .frame(egui::Frame::window(&ctx.global_style()).fill(p.panel));
    window.show(ctx, |ui| body(frame, ui, &mut state, 360.0));
    if open {
        frame.shortcuts = Some(state);
    }
}

/// A key pressed while a row listens becomes its shortcut; a clash is named and not taken.
pub fn capture(frame: &mut Frame, ctx: &egui::Context, state: &mut State) {
    let Some(id) = state.capturing else { return };
    let pressed = ctx.input(|i| {
        i.events.iter().find_map(|e| match e {
            egui::Event::Key { key, pressed: true, modifiers, .. } => Some((*key, *modifiers)),
            _ => None,
        })
    });
    let Some((key, modifiers)) = pressed else { return };
    ctx.input_mut(|i| i.events.clear());
    match key {
        egui::Key::Escape => state.capturing = None,
        egui::Key::Delete | egui::Key::Backspace => {
            frame.registry.set_shortcut(id, None);
            frame.settings_changed = true;
            state.capturing = None;
            state.message = None;
        }
        key => {
            let shortcut = Shortcut { ctrl: modifiers.ctrl || modifiers.command, shift: modifiers.shift, alt: modifiers.alt, key };
            match frame.registry.clash(id, shortcut) {
                Some(other) => state.message = Some(format!("{} is already {}.", shortcut.label(), other.label)),
                None => {
                    frame.registry.set_shortcut(id, Some(shortcut));
                    frame.settings_changed = true;
                    state.message = None;
                    state.capturing = None;
                }
            }
        }
    }
}

/// The filter, any clash, and every command's row, which listens for new keys when clicked.
pub fn body(frame: &mut Frame, ui: &mut egui::Ui, state: &mut State, height: f32) {
    let p = frame.theme.palette();
    ui.add(egui::TextEdit::singleline(&mut state.filter).hint_text("Find a command").desired_width(f32::INFINITY));
    ui.add_space(4.0);
    if let Some(message) = &state.message {
        ui.label(egui::RichText::new(message).color(egui::Color32::from_rgb(0xE0, 0xA3, 0x3B)));
    }
    egui::ScrollArea::vertical().max_height(height).show(ui, |ui| {
        let commands: Vec<_> = frame.registry.all().iter().filter(|c| super::palette::score(&state.filter, &format!("{} {}", c.menu, c.label)).is_some()).cloned().collect();
        for command in commands {
            let (rect, row) = ui.allocate_exact_size(egui::vec2(ui.available_width(), size::ROW), egui::Sense::click());
            let shown = if state.capturing == Some(command.id) { "Press keys…".to_string() } else { frame.registry.shortcut(command.id).map(|s| s.label()).unwrap_or_else(|| "—".to_string()) };
            super::widgets::named(&row, egui::WidgetType::Button, true, &format!("{} › {}: {shown}", command.menu, command.label));
            let listening = state.capturing == Some(command.id);
            if listening {
                ui.painter().rect_filled(rect, 3.0, p.accent_dim);
            } else if row.hovered() {
                ui.painter().rect_filled(rect, 3.0, p.hover);
            }
            let name = match command.submenu {
                Some(sub) => format!("{} › {} › {}", command.menu, sub, command.label),
                None => format!("{} › {}", command.menu, command.label),
            };
            let font = egui::FontId::proportional(size::TEXT);
            ui.painter().text(rect.left_center() + egui::vec2(8.0, 0.0), egui::Align2::LEFT_CENTER, name, font.clone(), p.text);
            ui.painter().text(rect.right_center() - egui::vec2(8.0, 0.0), egui::Align2::RIGHT_CENTER, shown, font, if listening { p.bright } else { p.muted });
            if row.clicked() {
                state.capturing = Some(command.id);
                state.message = None;
            }
        }
    });
}
