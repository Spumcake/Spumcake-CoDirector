//! 0.2's placeholder documents: the master timeline and the clip, which shows a glTF set in the viewport
//! when one is opened. Each registers its own menus; their commands arrive with later versions.

use crate::egui;
use crate::frame::{Command, Document, Registry, Tool, Track, tokens::size, widgets};
use crate::scene;
use crate::viewport;

pub const MASTER_TIMELINE: &str = "master_timeline";
pub const CLIP: &str = "clip";

/// The document kinds' own menus.
pub fn register(registry: &mut Registry) {
    registry.add(Command::new("timeline.add_shot", "Add Shot", "Timeline", 0).kind(MASTER_TIMELINE).later());
    registry.add(Command::new("timeline.add_track", "Add Track", "Timeline", 0).kind(MASTER_TIMELINE).later());
    registry.add(Command::new("timeline.export", "Export Video…", "Timeline", 1).kind(MASTER_TIMELINE).later());
    registry.add(Command::new("clip.import", "Import Media…", "Clip", 0).kind(CLIP).later());
    registry.add(Command::new("clip.add_track", "Add Track", "Clip", 0).kind(CLIP).later());
}

const SELECTION: Tool = Tool { id: "selection", label: "Selection", icon: "cursor-pointer", key: egui::Key::V, available: false, hint: "" };
const ORBIT: Tool = Tool { id: "orbit", label: "Orbit", icon: "view-360", key: egui::Key::O, available: true, hint: "Orbit · drag to turn the view about the set · Space for Hand" };
const FRAME: [u32; 2] = [1920, 1080];
const RATE: &str = "24 fps";

fn status(size: [u32; 2]) -> String {
    format!("{} × {} · {RATE}", size[0], size[1])
}

/// A timeline's empty tracks: the master timeline's shots, tall, then a video and an audio track, with the
/// controls their headers will have.
fn empty_timeline_tracks(shots: bool) -> Vec<Track> {
    let mut tracks = Vec::new();
    if shots {
        tracks.push(Track { id: String::new(), name: "Shots".into(), height: size::TRACK_TALL, controls: Vec::new() });
    }
    tracks.push(Track { id: "V1".into(), name: "Video 1".into(), height: size::TRACK, controls: vec!["eye", "lock"] });
    tracks.push(Track { id: "A1".into(), name: "Audio 1".into(), height: size::TRACK, controls: vec!["sound-high", "lock"] });
    tracks
}

/// How a scene file names the documents: the master timeline, an untitled clip by title, a set by path.
pub const MASTER_KEY: &str = "master timeline";
pub const CLIP_KEY: &str = "clip:";
pub const SET_KEY: &str = "set:";

const EMPTY_NOTE: &str = "Empty. Shots and clips arrive in a later version.";

/// The scene's master timeline: what is exported. Empty in 0.2; unsaved until the scene is saved.
pub struct MasterTimeline {
    pub scene: scene::Shared,
}

impl Document for MasterTimeline {
    fn kind(&self) -> &'static str {
        MASTER_TIMELINE
    }
    fn title(&self) -> String {
        "Master timeline".into()
    }
    fn icon(&self) -> &'static str {
        "align-left-box"
    }
    fn dirty(&self) -> bool {
        let scene = self.scene.borrow();
        scene.file.is_none() || scene.dirty
    }
    fn size(&self) -> [u32; 2] {
        FRAME
    }
    fn tools(&self) -> Vec<Tool> {
        vec![SELECTION]
    }
    fn canvas(&mut self, ui: &mut egui::Ui, artboard: egui::Rect, _tool: &str) {
        let p = crate::frame::Theme::Dark.palette();
        let text = format!("{} × {} · {RATE} · empty", FRAME[0], FRAME[1]);
        ui.painter().text(artboard.center(), egui::Align2::CENTER_CENTER, text, egui::FontId::proportional(12.0), p.dim);
    }
    fn timeline_name(&self) -> String {
        "Master timeline".into()
    }
    /// The scene's own document, which closes with the scene.
    fn closable(&self) -> bool {
        false
    }
    fn key(&self) -> String {
        MASTER_KEY.into()
    }
    fn timeline_rate(&self) -> Option<String> {
        Some(RATE.into())
    }
    fn timeline_note(&self) -> Option<String> {
        Some(EMPTY_NOTE.into())
    }
    fn tracks(&self) -> Vec<Track> {
        empty_timeline_tracks(true)
    }
    fn properties(&mut self, ui: &mut egui::Ui) {
        let p = palette(ui);
        if widgets::section(ui, "Master timeline", &p) {
            widgets::property_pair(ui, "Size", &FRAME[0].to_string(), "×", &FRAME[1].to_string(), &p);
            widgets::property_row(ui, "Frame rate", RATE, false, &p);
            widgets::property_row(ui, "Duration", "00:00:00:00", false, &p);
        }
        if !widgets::section(ui, "Scene", &p) {
            return;
        }
        let scene = self.scene.borrow();
        let folders = match scene.folders.as_slice() {
            [] => "None".to_string(),
            [one] => format!("1 · {}", one.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()),
            many => format!("{}", many.len()),
        };
        widgets::property_row(ui, "Folders", &folders, scene.folders.is_empty(), &p);
        let library = scene.library.as_ref().map(|l| l.display().to_string());
        widgets::property_row(ui, "Library", library.as_deref().unwrap_or("Not set"), library.is_none(), &p);
        let file = scene.file.as_ref().map(|f| f.display().to_string());
        widgets::property_row(ui, "File", file.as_deref().unwrap_or("Not saved"), file.is_none(), &p);
    }
    fn status(&self) -> Vec<String> {
        vec![status(FRAME)]
    }
}

/// A clip: an untitled placeholder in 0.2, or a glTF set shown in the viewport.
pub struct Clip {
    pub title: String,
    pub set: Option<viewport::Shared>,
}

impl Clip {
    pub fn untitled(number: usize) -> Self {
        Self { title: format!("Untitled clip {number}"), set: None }
    }
}

/// The palette the frame applied, read back from egui's visuals.
fn palette(ui: &egui::Ui) -> crate::frame::Palette {
    if ui.visuals().dark_mode { crate::frame::Theme::Dark.palette() } else { crate::frame::Theme::Light.palette() }
}

impl Document for Clip {
    fn kind(&self) -> &'static str {
        CLIP
    }
    fn title(&self) -> String {
        self.title.clone()
    }
    fn icon(&self) -> &'static str {
        if self.set.is_some() { "box-3d-point" } else { "movie" }
    }
    fn dirty(&self) -> bool {
        self.set.is_none()
    }
    fn size(&self) -> [u32; 2] {
        match &self.set {
            Some(set) => set.borrow().frame_size(),
            None => FRAME,
        }
    }
    fn tools(&self) -> Vec<Tool> {
        if self.set.is_some() { vec![ORBIT] } else { vec![SELECTION] }
    }
    /// The Orbit's options: the camera it starts from, and how many the set has.
    fn options(&mut self, ui: &mut egui::Ui, tool: &str) {
        let Some(set) = &self.set else { return };
        if tool != "orbit" {
            return;
        }
        let p = palette(ui);
        ui.label(egui::RichText::new("Camera").color(p.muted));
        let mut view = set.borrow_mut();
        let names: Vec<String> = view.scene.cameras.iter().map(|c| c.name.clone()).collect();
        let mut chosen = view.camera;
        let (icon, font) = crate::frame::tokens::icon("camera", 12.0);
        let mut shown = egui::text::LayoutJob::default();
        shown.append(&format!("{icon}  "), 0.0, egui::TextFormat::simple(font, p.muted));
        shown.append(&names[chosen], 0.0, egui::TextFormat::simple(egui::FontId::proportional(crate::frame::tokens::size::TEXT), p.text));
        egui::ComboBox::from_id_salt("set camera").selected_text(shown).width(160.0).show_ui(ui, |ui| {
            for (n, name) in names.iter().enumerate() {
                ui.selectable_value(&mut chosen, n, name);
            }
        });
        if chosen != view.camera {
            view.camera = chosen;
            view.orbit = [0.0, 0.0];
        }
        ui.label(egui::RichText::new(format!("{} cameras", names.len())).color(p.dim));
    }
    /// How the set is shown: the material preview now; Cycles' render arrives later.
    fn view_control(&mut self, ui: &mut egui::Ui) -> bool {
        if self.set.is_none() {
            return false;
        }
        let p = palette(ui);
        let button = ui.add(egui::Button::new("Material preview").min_size(egui::vec2(0.0, crate::frame::tokens::size::CONTROL)));
        egui::Popup::menu(&button).show(|ui| {
            widgets::menu_item(ui, "Material preview", widgets::Lead::Check(true), "", true, &p);
            widgets::menu_item(ui, "Rendered", widgets::Lead::Check(false), "", false, &p).on_disabled_hover_text(crate::frame::LATER);
        });
        ui.label(egui::RichText::new("View").color(p.muted));
        true
    }
    fn canvas(&mut self, ui: &mut egui::Ui, artboard: egui::Rect, tool: &str) {
        let p = palette(ui);
        let Some(set) = &self.set else {
            ui.painter().text(artboard.center(), egui::Align2::CENTER_CENTER, format!("{} · empty", self.title), egui::FontId::proportional(12.0), p.dim);
            return;
        };
        let ppp = ui.ctx().pixels_per_point();
        let mut view = set.borrow_mut();
        // The whole frame at this zoom, and the part of it in view, in physical pixels.
        let px = |v: f32| (v * ppp).round().max(0.0) as u32;
        let visible = artboard.intersect(ui.clip_rect());
        view.wanted = if visible.is_positive() {
            viewport::Part {
                full: bevy::math::UVec2::new(px(artboard.width()), px(artboard.height())),
                offset: bevy::math::UVec2::new(px(visible.left() - artboard.left()), px(visible.top() - artboard.top())),
                size: bevy::math::UVec2::new(px(visible.width()), px(visible.height())),
            }
        } else {
            viewport::Part::default()
        };
        if let Some((texture, [u, v], part)) = view.shown {
            // One texel a physical pixel where it was drawn for; scaled with the artboard until it is drawn again.
            let scale = artboard.width() / part.full.x.max(1) as f32;
            let min = artboard.min + egui::vec2(part.offset.x as f32, part.offset.y as f32) * scale;
            let rect = egui::Rect::from_min_size(min, egui::vec2(part.size.x as f32, part.size.y as f32) * scale);
            ui.painter().image(texture, rect, egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(u, v)), egui::Color32::WHITE);
        }
        // The Orbit turns the view as the pointer drags across the artboard.
        if tool == "orbit" {
            let response = ui.interact(ui.clip_rect(), ui.id().with("orbit"), egui::Sense::drag());
            if response.hovered() || response.dragged() {
                ui.ctx().set_cursor_icon(if response.dragged() { egui::CursorIcon::Grabbing } else { egui::CursorIcon::Grab });
            }
            let delta = response.drag_delta();
            if delta != egui::Vec2::ZERO {
                const RADIANS_PER_POINT: f32 = 0.008;
                view.orbit[0] += delta.x * RADIANS_PER_POINT;
                view.orbit[1] = (view.orbit[1] + delta.y * RADIANS_PER_POINT).clamp(-1.4, 1.4);
            }
        }
    }
    fn timeline_name(&self) -> String {
        // A set shown in a clip is a placeholder, with no timeline of its own yet, as the shell reference says.
        if self.set.is_some() { "No timeline".into() } else { self.title.clone() }
    }
    /// A set by its file; an untitled clip by its title.
    fn key(&self) -> String {
        match &self.set {
            Some(set) => format!("{SET_KEY}{}", set.borrow().path.display()),
            None => format!("{CLIP_KEY}{}", self.title),
        }
    }
    /// A set's clip has no timeline yet; an untitled clip's is empty.
    fn timeline_rate(&self) -> Option<String> {
        self.set.is_none().then(|| RATE.into())
    }
    fn timeline_note(&self) -> Option<String> {
        self.set.is_none().then(|| EMPTY_NOTE.into())
    }
    fn tracks(&self) -> Vec<Track> {
        if self.set.is_some() { Vec::new() } else { empty_timeline_tracks(false) }
    }
    fn properties(&mut self, ui: &mut egui::Ui) {
        let p = palette(ui);
        if widgets::section(ui, "Clip", &p) {
            let size = self.size();
            widgets::property_pair(ui, "Size", &size[0].to_string(), "×", &size[1].to_string(), &p);
            widgets::property_row(ui, "Frame rate", RATE, false, &p);
        }
        if let Some(set) = &self.set
            && widgets::section(ui, "Set", &p)
        {
            let view = set.borrow();
            let file = view.path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            widgets::property_row(ui, "File", &file, false, &p);
            widgets::property_row(ui, "Objects", &format!("{}", view.scene.meshes.len()), false, &p);
            widgets::property_row(ui, "Camera", &view.scene.cameras[view.camera].name, false, &p);
        }
    }
    fn status(&self) -> Vec<String> {
        match &self.set {
            Some(set) => {
                let view = set.borrow();
                vec![format!("{} objects · {} cameras", view.scene.meshes.len(), view.scene.cameras.len())]
            }
            None => vec![status(FRAME)],
        }
    }
}
