//! The command palette: every command in scope, found by typing part of its menu and label, with its
//! shortcut. Up and Down move, Enter runs, Esc closes.

use super::{Command, Frame, tokens::size};
use crate::egui;

#[derive(Default)]
pub struct State {
    query: String,
    selected: usize,
    focused: bool,
}

/// Whether every character of `query` appears in `text` in order, ignoring case, and how tightly: a lower
/// score is a better match.
pub fn score(query: &str, text: &str) -> Option<usize> {
    let text = text.to_lowercase();
    let query = query.to_lowercase();
    if query.is_empty() {
        return Some(0);
    }
    if let Some(at) = text.find(&query) {
        return Some(at);
    }
    let mut chars = text.char_indices();
    let mut first = None;
    let mut last = 0;
    for q in query.chars().filter(|c| !c.is_whitespace()) {
        let (i, _) = chars.find(|(_, c)| *c == q)?;
        first.get_or_insert(i);
        last = i;
    }
    Some(100 + last - first.unwrap_or(0))
}

fn path(command: &Command) -> String {
    match command.submenu {
        Some(sub) => format!("{} › {} › {}", command.menu, sub, command.label),
        None => format!("{} › {}", command.menu, command.label),
    }
}

pub fn show(frame: &mut Frame, ctx: &egui::Context) {
    let Some(mut state) = frame.palette.take() else { return };
    let p = frame.theme.palette();
    let kind = frame.kind();
    let mut found: Vec<(usize, Command)> = frame
        .registry
        .all()
        .iter()
        .filter(|c| frame.registry.in_scope(c, kind))
        .filter_map(|c| score(&state.query, &path(c)).map(|s| (s, c.clone())))
        .collect();
    found.sort_by_key(|(s, _)| *s);
    found.truncate(14);
    state.selected = state.selected.min(found.len().saturating_sub(1));

    let (up, down, enter, escape) = ctx.input_mut(|i| {
        (
            i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowUp),
            i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowDown),
            i.consume_key(egui::Modifiers::NONE, egui::Key::Enter),
            i.consume_key(egui::Modifiers::NONE, egui::Key::Escape),
        )
    });
    if up {
        state.selected = state.selected.saturating_sub(1);
    }
    if down && state.selected + 1 < found.len() {
        state.selected += 1;
    }
    let mut run = None;
    if enter && let Some((_, c)) = found.get(state.selected) {
        run = Some(c.id);
    }
    let mut close = escape || run.is_some();

    let width = 560.0;
    let top = egui::pos2(ctx.content_rect().center().x - width / 2.0, size::MENUBAR + size::OPTIONS_BAR + 8.0);
    let area = egui::Area::new(egui::Id::new("command palette")).order(egui::Order::Foreground).fixed_pos(top).show(ctx, |ui| {
        egui::Frame::popup(ui.style()).fill(p.menu).inner_margin(egui::Margin::same(4)).show(ui, |ui| {
            ui.set_width(width);
            let edit = egui::TextEdit::singleline(&mut state.query).hint_text("Type a command").desired_width(f32::INFINITY);
            let response = ui.add(edit);
            if !state.focused {
                response.request_focus();
                state.focused = true;
            }
            if response.changed() {
                state.selected = 0;
            }
            ui.add_space(2.0);
            for (n, (_, command)) in found.iter().enumerate() {
                let (rect, row) = ui.allocate_exact_size(egui::vec2(width, size::ROW), egui::Sense::click());
                let why = frame.unavailable(command);
                super::widgets::named(&row, egui::WidgetType::Button, why.is_none(), &path(command));
                if n == state.selected {
                    ui.painter().rect_filled(rect, 3.0, p.accent);
                } else if row.hovered() {
                    ui.painter().rect_filled(rect, 3.0, p.hover);
                }
                let text = if n == state.selected { egui::Color32::WHITE } else if why.is_none() { p.text } else { p.dim };
                let font = egui::FontId::proportional(size::TEXT);
                ui.painter().text(rect.left_center() + egui::vec2(8.0, 0.0), egui::Align2::LEFT_CENTER, path(command), font.clone(), text);
                let right = frame.registry.shortcut(command.id).map(|s| s.label()).unwrap_or_default();
                let right = match why {
                    None => right,
                    Some(why) => why.to_string(),
                };
                let dim = if n == state.selected { egui::Color32::WHITE } else { p.dim };
                ui.painter().text(rect.right_center() - egui::vec2(8.0, 0.0), egui::Align2::RIGHT_CENTER, right, egui::FontId::proportional(size::SMALL_TEXT), dim);
                if row.clicked() && why.is_none() {
                    run = Some(command.id);
                    close = true;
                }
            }
            if found.is_empty() {
                ui.label(egui::RichText::new("No command matches").color(p.dim));
            }
        });
    });
    if area.response.clicked_elsewhere() {
        close = true;
    }
    if !close {
        frame.palette = Some(state);
    }
    if let Some(id) = run {
        frame.run(id);
    }
}
