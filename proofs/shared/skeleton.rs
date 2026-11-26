//! The frame's skeleton for the window-owner proof, in egui alone, built unchanged against egui 0.36
//! (Bevy owns the window) and 0.37 (egui owns it): a menubar, an options bar, three resizable docks, the
//! viewport in the middle, and a status bar. It records every frame's time so the two arrangements can be
//! measured the same way.

use crate::egui;
use std::time::Instant;

/// One drawn frame: when it began, and how long the frame's own work took on the CPU.
#[derive(Clone, Copy, Debug)]
pub struct FrameRecord {
    pub at: f64,
    pub cpu_ms: f64,
    /// Whether the 3D view was drawn again in this frame.
    pub viewport_drawn: bool,
}

pub struct Skeleton {
    started: Instant,
    /// When `started` was, in seconds since 1970, to line frames up with the input tool's events.
    started_wall: f64,
    pub frames: Vec<FrameRecord>,
    /// The frame's middle, where the view goes, in physical pixels, as the last frame laid it out.
    pub viewport_px: [u32; 2],
    pub status: String,
    /// The last pen pressure read, and every one read, with its time.
    pub pen: Option<f32>,
    pub pen_events: Vec<(f64, f32)>,
    /// The left, right and bottom docks' sizes when the window opens.
    pub docks: [f32; 3],
}

impl Default for Skeleton {
    fn default() -> Self {
        Self {
            started: Instant::now(),
            started_wall: std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs_f64(),
            frames: Vec::new(),
            viewport_px: [0, 0],
            status: String::new(),
            pen: None,
            pen_events: Vec::new(),
            docks: [320.0, 280.0, 220.0],
        }
    }
}

impl Skeleton {
    /// A skeleton whose docks open at these sizes: left, right, bottom.
    pub fn with_docks(docks: [f32; 3]) -> Self {
        Self { docks, ..Self::default() }
    }

    /// When the skeleton started; frame times are seconds since then.
    pub fn started(&self) -> Instant {
        self.started
    }

    pub fn now(&self) -> f64 {
        self.started.elapsed().as_secs_f64()
    }

    pub fn pen_pressure(&mut self, pressure: f32) {
        let at = self.now();
        self.pen = Some(pressure);
        self.pen_events.push((at, pressure));
    }

    pub fn record(&mut self, began: f64, viewport_drawn: bool) {
        let cpu_ms = (self.now() - began) * 1000.0;
        self.frames.push(FrameRecord { at: began, cpu_ms, viewport_drawn });
    }

    /// Writes the frame log as JSON lines.
    pub fn write_log(&self, path: &std::path::Path) {
        let mut text = format!("{{\"started_wall\":{:.6}}}\n", self.started_wall);
        for f in &self.frames {
            text.push_str(&format!(
                "{{\"at\":{:.6},\"cpu_ms\":{:.3},\"viewport_drawn\":{}}}\n",
                f.at, f.cpu_ms, f.viewport_drawn
            ));
        }
        for (at, pressure) in &self.pen_events {
            text.push_str(&format!("{{\"at\":{at:.6},\"pen\":{pressure:.4}}}\n"));
        }
        std::fs::write(path, text).expect("could not write the frame log");
    }
}

const MENUS: [&str; 7] = ["File", "Edit", "View", "Timeline", "Window", "Assistant", "Help"];

fn bar(ui: &mut egui::Ui, height: f32, fill: egui::Color32, add: impl FnOnce(&mut egui::Ui)) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), height), egui::Sense::hover());
    ui.painter().rect_filled(rect, 0.0, fill);
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect.shrink2(egui::vec2(8.0, 0.0))).layout(egui::Layout::left_to_right(egui::Align::Center)));
    add(&mut child);
}

/// Draws the skeleton into `ui`, which covers the window, and the viewport's texture in its middle at one
/// texel a physical pixel. Returns the viewport's size in physical pixels.
/// `viewport` is the view's texture, where the drawn view ends in it as texture coordinates, and its size in
/// physical pixels; it is shown centred in the frame's middle, with bars around it where it does not fill it.
pub fn show(ui: &mut egui::Ui, skeleton: &mut Skeleton, viewport: Option<(egui::TextureId, [f32; 2], [u32; 2])>) -> [u32; 2] {
    let panel = egui::Color32::from_gray(0x2E);
    let bar_fill = egui::Color32::from_gray(0x26);
    let frame = egui::Frame::NONE.fill(panel).stroke(egui::Stroke::new(1.0, egui::Color32::from_gray(0x19)));

    egui::Panel::top("menubar").exact_size(24.0).frame(egui::Frame::NONE.fill(bar_fill)).show(ui, |ui| {
        ui.horizontal_centered(|ui| {
            ui.add_space(8.0);
            for m in MENUS {
                ui.label(m);
                ui.add_space(8.0);
            }
        });
    });
    egui::Panel::top("options").exact_size(32.0).frame(egui::Frame::NONE.fill(egui::Color32::from_gray(0x2A))).show(ui, |ui| {
        ui.horizontal_centered(|ui| {
            ui.add_space(8.0);
            ui.label("Orbit");
        });
    });
    egui::Panel::bottom("status").exact_size(22.0).frame(egui::Frame::NONE.fill(egui::Color32::from_gray(0x1A))).show(ui, |ui| {
        ui.horizontal_centered(|ui| {
            ui.add_space(8.0);
            ui.label(egui::RichText::new(&skeleton.status).size(11.0));
            if let Some(p) = skeleton.pen {
                ui.label(egui::RichText::new(format!("pen pressure {p:.3}")).size(11.0));
            }
        });
    });
    egui::Panel::left("left dock").resizable(true).default_size(skeleton.docks[0]).min_size(220.0).frame(frame).show(ui, |ui| {
        bar(ui, 24.0, bar_fill, |ui| {
            ui.label("Assistant");
        });
        ui.allocate_rect(ui.available_rect_before_wrap(), egui::Sense::hover());
    });
    egui::Panel::right("right dock").resizable(true).default_size(skeleton.docks[1]).min_size(220.0).frame(frame).show(ui, |ui| {
        bar(ui, 24.0, bar_fill, |ui| {
            ui.label("Properties");
        });
        ui.allocate_rect(ui.available_rect_before_wrap(), egui::Sense::hover());
    });
    egui::Panel::bottom("bottom dock").resizable(true).default_size(skeleton.docks[2]).min_size(120.0).frame(frame).show(ui, |ui| {
        bar(ui, 24.0, bar_fill, |ui| {
            ui.label("Timeline");
        });
        ui.allocate_rect(ui.available_rect_before_wrap(), egui::Sense::hover());
    });
    egui::CentralPanel::default().frame(egui::Frame::NONE.fill(egui::Color32::from_gray(0x28))).show(ui, |ui| {
        let rect = ui.available_rect_before_wrap();
        let ppp = ui.ctx().pixels_per_point();
        let px = [(rect.width() * ppp).floor().max(1.0) as u32, (rect.height() * ppp).floor().max(1.0) as u32];
        skeleton.viewport_px = px;
        if let Some((texture, [u, v], drawn)) = viewport {
            let size = egui::vec2(drawn[0] as f32 / ppp, drawn[1] as f32 / ppp);
            // Centred on whole physical pixels, so the view is shown one texel a pixel.
            let offset = egui::vec2(((px[0] - drawn[0].min(px[0])) / 2) as f32 / ppp, ((px[1] - drawn[1].min(px[1])) / 2) as f32 / ppp);
            let image_rect = egui::Rect::from_min_size(rect.min + offset, size);
            ui.painter().image(texture, image_rect, egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(u, v)), egui::Color32::WHITE);
        }
        ui.allocate_rect(rect, egui::Sense::hover());
    });
    skeleton.viewport_px
}
