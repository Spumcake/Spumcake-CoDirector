//! 0.2's panels, side views, rail popups and status items, registered into the frame. They read the active
//! document only through the frame's `Document` trait and never ask which kind it is.

mod explorer;
mod start;

pub use explorer::{Explorer, Library, Placeholder};
pub use start::StartScreen;

use crate::egui;
use crate::frame::{Context, Dock, LATER, Panel, StatusItem, tokens::size, widgets};

/// The conversation, docked like any panel. The assistant arrives in a later version.
pub struct Assistant;

impl Panel for Assistant {
    fn id(&self) -> &'static str {
        "assistant"
    }
    fn title(&self) -> &'static str {
        "Assistant"
    }
    fn icon(&self) -> &'static str {
        "chat-lines"
    }
    fn dock(&self) -> Dock {
        Dock::Left
    }
    fn ui(&mut self, ui: &mut egui::Ui, cx: &mut Context) {
        let p = cx.palette;
        let (header, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), size::ROW + 2.0), egui::Sense::hover());
        ui.painter().text(header.left_center() + egui::vec2(8.0, 0.0), egui::Align2::LEFT_CENTER, "No session", egui::FontId::proportional(size::TEXT), p.muted);
        ui.painter().hline(header.x_range(), header.bottom() - 0.5, egui::Stroke::new(1.0, p.divider));
        // New session, at the header's right, until sessions arrive with the assistant.
        let mut end = ui.new_child(egui::UiBuilder::new().max_rect(header.shrink2(egui::vec2(4.0, 0.0))).layout(egui::Layout::right_to_left(egui::Align::Center)));
        let new = end.add_enabled_ui(false, |ui| widgets::icon_button(ui, "plus", false, &p)).inner;
        widgets::named(&new, egui::WidgetType::Button, false, "New session");
        new.on_disabled_hover_text(format!("New session · {LATER}"));
        widgets::muted_line(ui, "The assistant arrives in a later version.", &p);
        // The composer, at the foot, drawn as it will be, every control disabled until then.
        let foot = ui.max_rect();
        let composer = egui::Rect::from_min_max(egui::pos2(foot.left() + 8.0, foot.bottom() - 8.0 - 70.0), egui::pos2(foot.right() - 8.0, foot.bottom() - 8.0));
        let response = ui.interact(composer, ui.id().with("composer"), egui::Sense::hover());
        ui.painter().rect(composer, 3.0, p.field, egui::Stroke::new(1.0, p.line), egui::StrokeKind::Inside);
        ui.painter().text(composer.left_top() + egui::vec2(8.0, 8.0), egui::Align2::LEFT_TOP, "Ask about this scene…", egui::FontId::proportional(13.0), p.dim);
        let mut x = composer.left() + 14.0;
        let y = composer.bottom() - 13.0;
        for icon in ["plus", "at-sign", "slash"] {
            widgets::icon_glyph(ui.painter(), egui::pos2(x, y), icon, 14.0, p.dim);
            x += 22.0;
        }
        for label in ["Model", "Ask first"] {
            ui.painter().text(egui::pos2(x, y), egui::Align2::LEFT_CENTER, label, egui::FontId::proportional(size::SMALL_TEXT), p.dim);
            x += 52.0;
        }
        let send = egui::Rect::from_center_size(egui::pos2(composer.right() - 14.0, y), egui::vec2(22.0, 22.0));
        ui.painter().rect_filled(send, 3.0, p.accent.gamma_multiply(0.5));
        widgets::icon_glyph(ui.painter(), send.center(), "arrow-up", 14.0, egui::Color32::from_white_alpha(160));
        response.on_hover_text(LATER);
    }
}

/// The active document's own sections.
pub struct Properties;

impl Panel for Properties {
    fn id(&self) -> &'static str {
        "properties"
    }
    fn title(&self) -> &'static str {
        "Properties"
    }
    fn icon(&self) -> &'static str {
        "settings"
    }
    fn dock(&self) -> Dock {
        Dock::Right
    }
    fn height(&self) -> Option<f32> {
        Some(300.0)
    }
    fn ui(&mut self, ui: &mut egui::Ui, cx: &mut Context) {
        match cx.document.as_deref_mut() {
            Some(document) => document.properties(ui),
            None => widgets::muted_line(ui, "Nothing is open.", &cx.palette),
        }
    }
}

/// Where the pointer is on the artboard, and the document's size, as Photoshop's Info panel shows them.
pub struct Info;

impl Panel for Info {
    fn id(&self) -> &'static str {
        "info"
    }
    fn title(&self) -> &'static str {
        "Info"
    }
    fn icon(&self) -> &'static str {
        "info-circle"
    }
    fn dock(&self) -> Dock {
        Dock::Right
    }
    fn ui(&mut self, ui: &mut egui::Ui, cx: &mut Context) {
        let p = cx.palette;
        match cx.pointer {
            Some(at) => widgets::property_pair(ui, "Pointer", &format!("X {:.0}", at.x), "", &format!("Y {:.0}", at.y), &p),
            None => widgets::property_pair(ui, "Pointer", "X —", "", "Y —", &p),
        }
        if let Some(document) = cx.document.as_deref() {
            let [w, h] = document.size();
            widgets::property_row(ui, "Document", &format!("{w} × {h} px"), false, &p);
        }
    }
}

/// The active document's timeline: a transport, its rate, its name, snapping and the timeline's zoom; a ruler
/// in timecode; and its tracks, empty in 0.2.
pub struct Timeline {
    /// Points a second on the ruler, which the zoom slider sets.
    second: f32,
}

impl Default for Timeline {
    fn default() -> Self {
        Self { second: 160.0 }
    }
}

impl Panel for Timeline {
    fn id(&self) -> &'static str {
        "timeline"
    }
    fn title(&self) -> &'static str {
        "Timeline"
    }
    fn icon(&self) -> &'static str {
        "align-left-box"
    }
    fn dock(&self) -> Dock {
        Dock::Bottom
    }
    fn ui(&mut self, ui: &mut egui::Ui, cx: &mut Context) {
        let p = cx.palette;
        let Some(document) = cx.document.as_deref() else {
            widgets::muted_line(ui, "Nothing is open.", &p);
            return;
        };
        let full = ui.available_rect_before_wrap();
        let font = egui::FontId::proportional(size::TEXT);
        // The header: transport, timecode, rate and name on the left; snapping and zoom on the right.
        let head = egui::Rect::from_min_size(full.min, egui::vec2(full.width(), size::TIMELINE_HEADER));
        ui.painter().rect_filled(head, 0.0, p.bar);
        ui.painter().hline(head.x_range(), head.bottom() - 0.5, egui::Stroke::new(1.0, p.divider));
        let mut bar = ui.new_child(egui::UiBuilder::new().max_rect(head.shrink2(egui::vec2(8.0, 0.0))).layout(egui::Layout::left_to_right(egui::Align::Center)));
        bar.spacing_mut().item_spacing.x = 6.0;
        for (icon, name) in [("skip-prev", "Previous"), ("play", "Play"), ("skip-next", "Next")] {
            let button = bar.add_enabled_ui(false, |ui| widgets::icon_button(ui, icon, false, &p)).inner;
            widgets::named(&button, egui::WidgetType::Button, false, name);
            button.on_disabled_hover_text(format!("{name} · {LATER}"));
        }
        bar.add_space(4.0);
        bar.label(egui::RichText::new("00:00:00:00").color(p.bright));
        bar.label(egui::RichText::new("/ 00:00:00:00").color(p.muted));
        if let Some(rate) = document.timeline_rate() {
            widgets::field(&mut bar, &rate, 52.0, &p).on_hover_text(format!("Frame rate · {LATER}"));
        }
        widgets::separator(&mut bar, &p);
        bar.label(egui::RichText::new(document.timeline_name()).color(p.muted));
        bar.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.spacing_mut().slider_width = 80.0;
            ui.add(egui::Slider::new(&mut self.second, 40.0..=640.0).logarithmic(true).show_value(false)).on_hover_text("Timeline zoom");
            widgets::icon_glyph(ui.painter(), ui.cursor().right_center() - egui::vec2(8.0, 0.0), "search", 12.0, p.muted);
            ui.add_space(18.0);
            widgets::separator(ui, &p);
            let snap = ui.add_enabled_ui(false, |ui| widgets::icon_button(ui, "magnet", false, &p)).inner;
            widgets::named(&snap, egui::WidgetType::Button, false, "Snapping");
            snap.on_disabled_hover_text(format!("Snapping · {LATER}"));
        });
        // The ruler and the tracks.
        let painter = ui.painter_at(full);
        let headers = size::TRACK_HEADERS;
        let ruler = egui::Rect::from_min_max(egui::pos2(full.left() + headers, head.bottom()), egui::pos2(full.right(), head.bottom() + size::TIMELINE_RULER));
        painter.rect_filled(egui::Rect::from_min_max(egui::pos2(full.left(), head.bottom()), egui::pos2(full.left() + headers, full.bottom())), 0.0, p.bar2);
        painter.rect_filled(ruler, 0.0, p.bar2);
        painter.hline(egui::Rangef::new(full.left(), full.right()), ruler.bottom() - 0.5, egui::Stroke::new(1.0, p.divider));
        painter.vline(full.left() + headers, egui::Rangef::new(head.bottom(), full.bottom()), egui::Stroke::new(1.0, p.divider));
        // A labelled second every 80 points or more, and tenths between when there is room.
        let every = (80.0 / self.second).ceil().max(1.0) as i64;
        let tenths = self.second >= 100.0;
        let step = if tenths { self.second / 10.0 } else { self.second };
        let mut t = 0i64;
        while ruler.left() + t as f32 * step < ruler.right() {
            let xx = ruler.left() + t as f32 * step;
            let whole = if tenths { t % 10 == 0 } else { true };
            let seconds = if tenths { t / 10 } else { t };
            let labelled = whole && seconds % every == 0;
            let len = if labelled { size::TIMELINE_RULER } else { 5.0 };
            painter.vline(xx.round() + 0.5, egui::Rangef::new(ruler.bottom() - len, ruler.bottom()), egui::Stroke::new(1.0, p.dim));
            if labelled {
                painter.text(egui::pos2(xx + 3.0, ruler.top() + 2.0), egui::Align2::LEFT_TOP, format!("00:00:{:02}:00", seconds), egui::FontId::proportional(10.0), p.muted);
            }
            t += 1;
        }
        let mut y = ruler.bottom();
        for track in document.tracks() {
            let row = egui::Rect::from_min_max(egui::pos2(full.left(), y), egui::pos2(full.right(), y + track.height));
            painter.hline(row.x_range(), row.bottom() - 0.5, egui::Stroke::new(1.0, p.track));
            let header = ui.interact(egui::Rect::from_min_size(row.min, egui::vec2(headers, track.height)), ui.id().with(("track", &track.name)), egui::Sense::hover());
            widgets::named(&header, egui::WidgetType::Label, true, &track.name);
            painter.text(egui::pos2(row.left() + 8.0, row.center().y), egui::Align2::LEFT_CENTER, &track.id, egui::FontId::proportional(size::SMALL_TEXT), p.dim);
            painter.text(egui::pos2(row.left() + 32.0, row.center().y), egui::Align2::LEFT_CENTER, &track.name, font.clone(), p.text);
            // Its controls, such as showing and locking, arrive with editing.
            for (k, icon) in track.controls.iter().enumerate() {
                let at = egui::pos2(row.left() + headers - 40.0 + k as f32 * 20.0, row.center().y);
                widgets::icon_glyph(&painter, at, icon, 12.0, p.dim);
                let control = ui.interact(egui::Rect::from_center_size(at, egui::vec2(18.0, 18.0)), header.id.with(k), egui::Sense::hover());
                control.on_hover_text(LATER);
            }
            y += track.height;
        }
        if let Some(note) = document.timeline_note() {
            painter.text(egui::pos2(ruler.left() + 12.0, y + 14.0), egui::Align2::LEFT_TOP, note, font, p.dim);
        }
        // The playhead, with its head on the ruler.
        let x = ruler.left();
        painter.vline(x, egui::Rangef::new(head.bottom(), full.bottom()), egui::Stroke::new(1.0, p.accent));
        let top = ruler.top() + 2.0;
        painter.add(egui::Shape::convex_polygon(
            vec![egui::pos2(x - 5.0, top), egui::pos2(x + 5.0, top), egui::pos2(x + 5.0, top + 7.0), egui::pos2(x, top + 12.0), egui::pos2(x - 5.0, top + 7.0)],
            p.accent,
            egui::Stroke::NONE,
        ));
        ui.allocate_rect(full, egui::Sense::hover());
    }
}

/// "No jobs running": jobs arrive with the assistant.
pub struct Jobs;

impl StatusItem for Jobs {
    fn text(&self) -> String {
        "No jobs running".into()
    }
}

pub struct AssistantState;

impl StatusItem for AssistantState {
    fn text(&self) -> String {
        "Assistant not yet available".into()
    }
}
