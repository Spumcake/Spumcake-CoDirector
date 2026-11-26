//! The frame: the menubar, options bar, rail and side panel, docks, document tabs, tool column, canvas
//! and status bar, in egui alone. It names no document, panel, viewport or Bevy code: documents, panels,
//! side views, rail popups and status items register into it, and it draws them through these traits.

pub mod commands;
pub mod tokens;
pub mod widgets;

mod canvas;
pub use canvas::Fit;
mod menubar;
mod palette;
mod rail;
mod shortcuts;
mod status;
mod docks;
mod settings;
mod tabs;
pub mod layout;

use crate::egui;
pub use commands::{Command, LATER, Registry, Scope, Shortcut};
pub use tokens::{Palette, Theme};
use tokens::size;

/// A tool a document offers in the tool column.
#[derive(Clone, Debug)]
pub struct Tool {
    pub id: &'static str,
    pub label: &'static str,
    pub icon: &'static str,
    pub key: egui::Key,
    /// False for a tool whose feature arrives later: shown, disabled, with a tooltip.
    pub available: bool,
    /// What the status bar says while the pointer is on the canvas with it.
    pub hint: &'static str,
}

/// A track of a document's timeline, as the Timeline panel shows it: its short id, its name, its height, and
/// the Iconoir icons of its header's controls, which arrive with editing.
#[derive(Clone, Debug)]
pub struct Track {
    pub id: String,
    pub name: String,
    pub height: f32,
    pub controls: Vec<&'static str>,
}

/// An open document. It owns its content and whether it is saved; the frame shows it.
pub trait Document {
    /// The kind it registered its menus under, such as the master timeline's.
    fn kind(&self) -> &'static str;
    fn title(&self) -> String;
    fn icon(&self) -> &'static str;
    fn dirty(&self) -> bool {
        false
    }
    /// Whether its tab closes; the master timeline closes only with its scene.
    fn closable(&self) -> bool {
        true
    }
    /// What a scene file names it by, so the app can open it again.
    fn key(&self) -> String {
        self.title()
    }
    /// Its frame in pixels, which the canvas shows as the artboard.
    fn size(&self) -> [u32; 2];
    /// Its own tools; the frame adds Hand and Zoom after them.
    fn tools(&self) -> Vec<Tool> {
        Vec::new()
    }
    /// The options bar's contents for one of its own tools.
    fn options(&mut self, _ui: &mut egui::Ui, _tool: &str) {}
    /// Draws into the artboard, with the tool in use, which is the Hand while Space is held.
    fn canvas(&mut self, _ui: &mut egui::Ui, _artboard: egui::Rect, _tool: &str) {}
    /// Its own control at the options bar's right end, in place of the zoom, such as a set's view; returns
    /// whether it drew one.
    fn view_control(&mut self, _ui: &mut egui::Ui) -> bool {
        false
    }
    fn timeline_name(&self) -> String {
        self.title()
    }
    /// Its timeline's frame rate, such as "24 fps", or none.
    fn timeline_rate(&self) -> Option<String> {
        None
    }
    /// A line across its timeline's empty tracks, or none.
    fn timeline_note(&self) -> Option<String> {
        None
    }
    fn tracks(&self) -> Vec<Track> {
        Vec::new()
    }
    /// Its sections for the Properties panel.
    fn properties(&mut self, _ui: &mut egui::Ui) {}
    /// Its items for the status bar.
    fn status(&self) -> Vec<String> {
        Vec::new()
    }
    /// Runs one of its kind's commands.
    fn run(&mut self, _command: &str) {}
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dock {
    Left,
    Right,
    Bottom,
}

/// What a panel or side view is given each frame.
pub struct Context<'a> {
    pub document: Option<&'a mut dyn Document>,
    /// The pointer on the artboard, in the document's pixels.
    pub pointer: Option<egui::Pos2>,
    pub palette: Palette,
    /// Commands to run, as if chosen from a menu.
    pub commands: &'a mut Vec<&'static str>,
    /// Every command and its shortcut, to show the user's own.
    pub registry: &'a Registry,
}

/// A docked panel, such as Properties.
pub trait Panel {
    fn id(&self) -> &'static str;
    fn title(&self) -> &'static str;
    fn icon(&self) -> &'static str;
    fn dock(&self) -> Dock;
    fn ui(&mut self, ui: &mut egui::Ui, cx: &mut Context);
    /// Its group's height in a dock of several groups, as the shell reference gives Properties 300; none
    /// shares what the others leave.
    fn height(&self) -> Option<f32> {
        None
    }
}

/// What the frame shows in place of the docks and the documents when no scene is open: the start screen.
pub trait Home {
    fn ui(&mut self, ui: &mut egui::Ui, cx: &mut Context);
    /// Why the commands that need a document or the docks cannot run while it shows.
    fn reason(&self) -> &'static str;
    /// Its items for the status bar's right end, such as the version.
    fn status(&self) -> Vec<String> {
        Vec::new()
    }
    /// The status bar's line while nothing under the pointer has a hint.
    fn idle(&self) -> Option<&'static str> {
        None
    }
}

/// The document area's tab groups, by document key, as a scene file keeps them.
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Arrangement {
    pub groups: Vec<ArrangedGroup>,
    pub focused: usize,
    pub split: f32,
}

#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct ArrangedGroup {
    pub documents: Vec<String>,
    pub active: usize,
}

/// What one of the rail's top items shows in the side panel, such as the Explorer.
pub trait SideView {
    fn id(&self) -> &'static str;
    fn title(&self) -> &'static str;
    fn icon(&self) -> &'static str;
    fn ui(&mut self, ui: &mut egui::Ui, cx: &mut Context);
    /// Its buttons at the right end of the side panel's heading, laid out right to left.
    fn actions(&mut self, _ui: &mut egui::Ui, _cx: &mut Context) {}
    /// The shortcut that shows it, which View's command for it carries.
    fn shortcut(&self) -> Option<Shortcut> {
        None
    }
}

/// One of the rail's bottom items, which opens a menu of commands, with an optional line above them.
#[derive(Clone, Debug)]
pub struct RailPopup {
    pub id: &'static str,
    pub title: &'static str,
    pub icon: &'static str,
    pub note: Option<String>,
    pub commands: Vec<&'static str>,
}

/// An item of the status bar that is not the document's, such as the jobs running.
pub trait StatusItem {
    fn text(&self) -> String;
}

/// The canvas's view of one document: its zoom, and where the artboard's centre sits from the canvas's.
#[derive(Clone, Copy, Debug)]
pub struct View {
    pub zoom: f32,
    pub pan: egui::Vec2,
    /// How to fit the artboard to the canvas the next time it is drawn.
    pub fit: Option<Fit>,
}

/// Where each region was drawn in the last frame, in points, for tests that measure the frame.
#[derive(Clone, Debug, PartialEq)]
pub struct Regions {
    pub menubar: egui::Rect,
    pub options_bar: egui::Rect,
    pub status_bar: egui::Rect,
    pub rail: egui::Rect,
    pub side_panel: Option<egui::Rect>,
    pub left_dock: Option<egui::Rect>,
    pub right_dock: Option<egui::Rect>,
    pub bottom_dock: Option<egui::Rect>,
    pub tool_column: egui::Rect,
    /// The document area, of one tab group or two.
    pub document_area: egui::Rect,
    pub document_tabs: egui::Rect,
    pub canvas: egui::Rect,
}

struct Open {
    document: Box<dyn Document>,
    tool: &'static str,
    view: View,
}


/// The frame's own tools, after every document's.
pub const HAND: Tool = Tool { id: "hand", label: "Hand", icon: "drag-hand-gesture", key: egui::Key::H, available: true, hint: "Hand · drag to pan · Space for Hand from any tool" };
pub const ZOOM: Tool = Tool { id: "zoom", label: "Zoom", icon: "zoom-in", key: egui::Key::Z, available: true, hint: "Zoom · click to zoom in · Alt+click to zoom out · Space for Hand" };

pub struct Frame {
    pub registry: Registry,
    pub theme: Theme,
    pub scale: f32,
    documents: Vec<Open>,
    active: Option<usize>,
    views: Vec<Box<dyn SideView>>,
    popups: Vec<RailPopup>,
    panels: Vec<Box<dyn Panel>>,
    /// The side panel and the docks, which milestone 4 saves with the scene.
    pub layout: layout::Layout,
    /// A collapsed dock's panel open beside its strip, and where its strip button was drawn.
    flyout: Option<(Dock, String)>,
    flyout_anchor: Option<egui::Rect>,
    panel_drag: Option<docks::PanelDrag>,
    /// The document area's tab groups, the focused one, a tab being dragged, and closes waiting.
    doc_groups: Vec<tabs::DocGroup>,
    focused_group: usize,
    /// Where the split divides the document area, as a share of its width.
    split: f32,
    tab_drag: Option<tabs::TabDrag>,
    confirm_close: Option<usize>,
    pending_close: Vec<usize>,
    drop_focus: bool,
    /// This frame's grips and groups, as drawn, for resizing and dropping.
    grips: Vec<(docks::Grip, egui::Rect)>,
    grip_drag: Option<docks::GripDrag>,
    drawn: Vec<docks::Drawn>,
    /// The Hand's option: panning one document pans every open one, as Photoshop's Scroll All Windows.
    scroll_all: bool,
    status_items: Vec<Box<dyn StatusItem>>,
    palette: Option<palette::State>,
    shortcuts: Option<shortcuts::State>,
    settings: Option<settings::State>,
    home: Option<Box<dyn Home>>,
    /// Whether the start screen shows, with no scene open.
    pub show_home: bool,
    /// Commands the app says cannot run now, and why, such as Save Scene with no scene open.
    disabled: std::collections::BTreeMap<&'static str, &'static str>,
    menus: menubar::State,
    /// The hint for what is under the pointer, gathered as this frame draws; the status bar, drawn before
    /// most regions, shows the last frame's.
    hint: Option<String>,
    shown_hint: Option<String>,
    pointer: Option<egui::Pos2>,
    applied: Option<(Theme, f32)>,
    fonts: bool,
    /// Commands the frame does not run itself, for the app, from this frame.
    out: Vec<&'static str>,
    /// Whether settings the user changes (theme, scale, shortcuts) have changed since last read.
    settings_changed: bool,
    pub regions: Regions,
}

impl Default for Frame {
    fn default() -> Self {
        Self::new()
    }
}

impl Frame {
    pub fn new() -> Self {
        let mut frame = Self {
            registry: Registry::default(),
            theme: Theme::Dark,
            scale: 1.0,
            documents: Vec::new(),
            active: None,
            views: Vec::new(),
            popups: Vec::new(),
            panels: Vec::new(),
            layout: layout::Layout::default_for(&[], ""),
            flyout: None,
            flyout_anchor: None,
            panel_drag: None,
            doc_groups: Vec::new(),
            focused_group: 0,
            split: 0.5,
            tab_drag: None,
            confirm_close: None,
            pending_close: Vec::new(),
            drop_focus: false,
            grips: Vec::new(),
            grip_drag: None,
            drawn: Vec::new(),
            scroll_all: false,
            status_items: Vec::new(),
            palette: None,
            shortcuts: None,
            settings: None,
            home: None,
            show_home: false,
            disabled: Default::default(),
            menus: menubar::State::default(),
            hint: None,
            shown_hint: None,
            pointer: None,
            applied: None,
            fonts: false,
            out: Vec::new(),
            settings_changed: false,
            regions: Regions {
                menubar: egui::Rect::NOTHING,
                options_bar: egui::Rect::NOTHING,
                status_bar: egui::Rect::NOTHING,
                rail: egui::Rect::NOTHING,
                side_panel: None,
                left_dock: None,
                right_dock: None,
                bottom_dock: None,
                tool_column: egui::Rect::NOTHING,
                document_area: egui::Rect::NOTHING,
                document_tabs: egui::Rect::NOTHING,
                canvas: egui::Rect::NOTHING,
            },
        };
        for command in own_commands() {
            frame.registry.add(command);
        }
        frame
    }

    /// Adds a side view, with a View command that shows it.
    pub fn add_view(&mut self, view: Box<dyn SideView>) {
        let mut command = Command::new(leak(format!("view.show.{}", view.id())), view.title(), "View", 1);
        if let Some(shortcut) = view.shortcut() {
            command = command.shortcut(shortcut);
        }
        self.registry.add(command);
        if self.views.is_empty() {
            self.layout.side.view = view.id().to_string();
        }
        self.views.push(view);
    }
    pub fn add_popup(&mut self, popup: RailPopup) {
        self.popups.push(popup);
    }
    pub fn add_panel(&mut self, panel: Box<dyn Panel>) {
        let id = panel.id();
        self.registry.add(Command::new(leak(format!("window.panel.{id}")), panel.title(), "Window", 1));
        self.layout.reopen(id, panel.dock(), panel.height());
        self.panels.push(panel);
    }
    /// What the window's title shows before the active document's name, such as "Untitled scene".
    pub fn set_title(&mut self, title: &str) {
        self.menus.title = title.to_string();
    }
    /// Says a command cannot run now, and why, or that it can again.
    pub fn set_disabled(&mut self, id: &'static str, why: Option<&'static str>) {
        match why {
            Some(why) => self.disabled.insert(id, why),
            None => self.disabled.remove(id),
        };
    }

    pub fn set_home(&mut self, home: Box<dyn Home>) {
        self.home = Some(home);
    }

    /// Closes every document without asking, as closing a scene does once it has asked.
    pub fn close_all(&mut self) {
        self.documents.clear();
        self.doc_groups.clear();
        self.pending_close.clear();
        self.confirm_close = None;
        self.tab_drag = None;
        self.split = 0.5;
        self.sync_active();
    }

    /// The documents that would ask before closing: unsaved, and closable.
    pub fn unsaved_documents(&self) -> Vec<usize> {
        (0..self.documents.len()).filter(|&i| self.documents[i].document.closable() && self.documents[i].document.dirty()).collect()
    }

    /// The tab groups, by document key, to save with a scene.
    pub fn arrangement(&self) -> Arrangement {
        Arrangement {
            groups: self.doc_groups.iter().map(|g| ArrangedGroup { documents: g.docs.iter().map(|&d| self.documents[d].document.key()).collect(), active: g.active }).collect(),
            focused: self.focused_group,
            split: self.split,
        }
    }

    /// Arranges the open documents as a scene file saved them, matching them by key; any not named stay in
    /// the first group.
    pub fn arrange(&mut self, arrangement: &Arrangement) {
        let mut placed = vec![false; self.documents.len()];
        let mut groups = Vec::new();
        for g in &arrangement.groups {
            let mut docs = Vec::new();
            for key in &g.documents {
                if let Some(d) = (0..self.documents.len()).find(|&d| !placed[d] && self.documents[d].document.key() == *key) {
                    placed[d] = true;
                    docs.push(d);
                }
            }
            if !docs.is_empty() {
                groups.push(tabs::DocGroup { active: g.active.min(docs.len() - 1), docs });
            }
        }
        let rest: Vec<usize> = (0..self.documents.len()).filter(|&d| !placed[d]).collect();
        if !rest.is_empty() {
            if groups.is_empty() {
                groups.push(tabs::DocGroup::default());
            }
            groups[0].docs.extend(rest);
        }
        self.doc_groups = groups;
        self.focused_group = arrangement.focused;
        self.split = if arrangement.split > 0.0 { arrangement.split.clamp(0.2, 0.8) } else { 0.5 };
        self.sync_active();
    }

    /// Takes a saved layout, reconciled with what is registered: a panel it names that no longer exists is
    /// dropped; a registered panel it does not name goes to its own dock; an unknown side view falls back.
    pub fn set_layout(&mut self, mut layout: layout::Layout) {
        let known: Vec<&str> = self.panels.iter().map(|p| p.id()).collect();
        for dock in [Dock::Left, Dock::Right, Dock::Bottom] {
            let d = layout.dock_mut(dock);
            for g in &mut d.groups {
                g.panels.retain(|p| known.contains(&p.as_str()));
                g.active = g.active.min(g.panels.len().saturating_sub(1));
            }
            d.groups.retain(|g| !g.panels.is_empty());
        }
        // A panel the layout never knew of is new since it was saved, and goes to its own dock; one it knew of
        // and does not show, the user closed.
        for p in &self.panels {
            if !layout.shows(p.id()) && !layout.known.iter().any(|k| k == p.id()) {
                layout.reopen(p.id(), p.dock(), p.height());
            }
        }
        layout.known.clear();
        if !self.views.iter().any(|v| v.id() == layout.side.view) {
            layout.side.view = self.views.first().map(|v| v.id().to_string()).unwrap_or_default();
        }
        self.layout = layout;
        self.flyout = None;
    }

    /// The layout to save: as it is, with every panel registered, so reopening can tell closed from new.
    pub fn saved_layout(&self) -> layout::Layout {
        let mut layout = self.layout.clone();
        layout.known = self.panels.iter().map(|p| p.id().to_string()).collect();
        layout
    }

    /// The layout of a new scene: the shell reference's.
    pub fn reset_layout(&mut self) {
        self.layout = self.default_layout();
        self.flyout = None;
    }

    pub fn add_status_item(&mut self, item: Box<dyn StatusItem>) {
        self.status_items.push(item);
    }

    pub fn documents(&self) -> impl Iterator<Item = &dyn Document> {
        self.documents.iter().map(|o| o.document.as_ref())
    }

    pub fn active_document(&mut self) -> Option<&mut dyn Document> {
        let i = self.active?;
        Some(self.documents[i].document.as_mut())
    }

    pub fn active_index(&self) -> Option<usize> {
        self.active
    }

    /// The canvas's view of the document at `index`.
    pub fn view(&self, index: usize) -> Option<&View> {
        self.documents.get(index).map(|o| &o.view)
    }

    pub fn active_tool(&self) -> Option<&'static str> {
        self.active.map(|i| self.documents[i].tool)
    }

    /// The side panel's active view and whether it is open.
    pub fn side_panel(&self) -> (Option<&'static str>, bool) {
        (self.views.get(self.side_index()).map(|v| v.id()), self.layout.side.open)
    }

    /// The side view shown, by its place on the rail.
    fn side_index(&self) -> usize {
        self.views.iter().position(|v| v.id() == self.layout.side.view).unwrap_or(0)
    }

    fn panel_index(&self, id: &str) -> Option<usize> {
        self.panels.iter().position(|p| p.id() == id)
    }

    /// The document the frame follows: the focused group's active one.
    fn focused_document_index(&self) -> Option<usize> {
        self.active
    }

    /// The shell reference's layout, from what is registered: each panel in its own group in its dock.
    fn default_layout(&self) -> layout::Layout {
        let panels: Vec<(String, Dock, Option<f32>)> = self.panels.iter().map(|p| (p.id().to_string(), p.dock(), p.height())).collect();
        layout::Layout::default_for(&panels, self.views.first().map(|v| v.id()).unwrap_or(""))
    }

    /// Whether the user changed a setting since this was last asked.
    pub fn take_settings_changed(&mut self) -> bool {
        std::mem::take(&mut self.settings_changed)
    }

    /// Runs a command as if chosen from a menu: the frame's own here, a document's by that document, and
    /// the rest handed to the app by the next `show`'s result.
    pub fn run(&mut self, id: &'static str) {
        let Some(command) = self.registry.get(id) else { return };
        if self.unavailable(command).is_some() {
            return;
        }
        let scope = command.scope;
        match id {
            "view.command_palette" => self.palette = Some(palette::State::default()),
            "help.keyboard_shortcuts" => self.shortcuts = Some(shortcuts::State::default()),
            "edit.settings" => self.settings = Some(settings::State::default()),
            "view.side_panel" => {
                self.layout.side.open = !self.layout.side.open;
                self.layout.hidden = false;
            }
            "file.close_document" => {
                if let Some(i) = self.active {
                    self.close_document(i, false);
                }
            }
            "window.next_document" => self.cycle(1),
            "window.previous_document" => self.cycle(-1),
            "window.hide_panels" => {
                self.layout.hidden = !self.layout.hidden;
                self.flyout = None;
                // egui also took Tab to move the keyboard's focus; the frame keeps none.
                self.drop_focus = true;
            }
            "window.reset_layout" => {
                self.layout = self.default_layout();
                self.flyout = None;
            }
            "view.theme.dark" => self.set_theme(Theme::Dark),
            "view.theme.light" => self.set_theme(Theme::Light),
            "view.scale.90" => self.set_scale(0.9),
            "view.scale.100" => self.set_scale(1.0),
            "view.scale.125" => self.set_scale(1.25),
            "view.scale.150" => self.set_scale(1.5),
            "view.zoom_in" | "view.zoom_out" | "view.fit" | "view.actual_size" => {
                if let Some(i) = self.active {
                    let size = self.documents[i].document.size();
                    canvas::zoom_command(&mut self.documents[i].view, id, size);
                }
            }
            _ if id.starts_with("view.show.") => {
                let view = &id["view.show.".len()..];
                if self.views.iter().any(|v| v.id() == view) {
                    self.layout.side.view = view.to_string();
                    self.layout.side.open = true;
                    self.layout.hidden = false;
                }
            }
            _ if id.starts_with("window.panel.") => {
                let panel = &id["window.panel.".len()..];
                if let Some(p) = self.panels.iter().find(|p| p.id() == panel) {
                    let (pid, dock, height) = (p.id(), p.dock(), p.height());
                    if self.layout.shows(pid) {
                        self.layout.close(pid);
                    } else {
                        self.layout.reopen(pid, dock, height);
                    }
                }
            }
            _ => match scope {
                Scope::Kind(_) => {
                    if let Some(i) = self.active {
                        self.documents[i].document.run(id);
                    }
                }
                Scope::Frame => self.out.push(id),
            },
        }
    }

    pub fn set_theme(&mut self, theme: Theme) {
        if self.theme != theme {
            self.theme = theme;
            self.settings_changed = true;
        }
    }

    pub fn set_scale(&mut self, scale: f32) {
        if self.scale != scale {
            self.scale = scale;
            self.settings_changed = true;
        }
    }

    /// Whether a frame command shows a check beside it.
    /// Why a command cannot run now, if it cannot: its feature arrives later, or, like Close on the master
    /// timeline, it does not apply to the active document. Menus, the palette and shortcuts all ask this.
    pub fn unavailable(&self, command: &Command) -> Option<&'static str> {
        if !command.available {
            return Some(LATER);
        }
        if let Some(why) = self.disabled.get(command.id) {
            return Some(why);
        }
        // On the start screen, what works on documents, the side panel and the docks waits for a scene.
        let workspace = matches!(command.id, "view.side_panel" | "view.zoom_in" | "view.zoom_out" | "view.fit" | "view.actual_size")
            || command.id.starts_with("view.show.")
            || command.id.starts_with("window.");
        if self.show_home && workspace {
            return self.home.as_ref().map(|h| h.reason()).or(Some(""));
        }
        match command.id {
            "file.close_document" => match self.active.map(|i| &self.documents[i].document) {
                None => Some("Nothing is open."),
                Some(d) if !d.closable() => Some("The master timeline closes with its scene."),
                _ => None,
            },
            _ => None,
        }
    }

    fn checked(&self, id: &str) -> Option<bool> {
        Some(match id {
            "view.theme.dark" => self.theme == Theme::Dark,
            "view.theme.light" => self.theme == Theme::Light,
            "view.scale.90" => self.scale == 0.9,
            "view.scale.100" => self.scale == 1.0,
            "view.scale.125" => self.scale == 1.25,
            "view.scale.150" => self.scale == 1.5,
            "view.side_panel" => self.layout.side.open,
            "window.hide_panels" => self.layout.hidden,
            _ if id.starts_with("window.panel.") => self.layout.shows(&id["window.panel.".len()..]),
            _ => return None,
        })
    }

    fn kind(&self) -> Option<&'static str> {
        self.active.map(|i| self.documents[i].document.kind())
    }

    /// Draws the whole frame into `ui`, which covers the window, and returns the commands it leaves to the
    /// app, such as Open Folder.
    /// Draws the frame over the whole window, behind every popup and dialog, and returns the commands run.
    pub fn show_window(&mut self, ctx: &egui::Context) -> Vec<&'static str> {
        let mut root = egui::Ui::new(ctx.clone(), "frame".into(), egui::UiBuilder::new().layer_id(egui::LayerId::background()).max_rect(ctx.viewport_rect()));
        self.show(&mut root)
    }

    pub fn show(&mut self, ui: &mut egui::Ui) -> Vec<&'static str> {
        let ctx = ui.ctx().clone();
        // egui takes new fonts from the next frame, so the first frame installs them and draws nothing.
        if !self.fonts {
            tokens::install_fonts(&ctx);
            self.fonts = true;
            ctx.request_repaint();
            return Vec::new();
        }
        if self.applied != Some((self.theme, self.scale)) {
            tokens::apply(&ctx, self.theme, self.scale);
            self.applied = Some((self.theme, self.scale));
        }
        let p = self.theme.palette();
        self.shown_hint = self.hint.take();

        self.keyboard(&ctx);
        if std::mem::take(&mut self.drop_focus) {
            ctx.memory_mut(|m| {
                if let Some(id) = m.focused() {
                    m.surrender_focus(id);
                }
                // The move to the next widget egui took from Tab is still pending this pass; cancel it too.
                m.move_focus(egui::FocusDirection::None);
            });
        }

        self.regions.menubar = egui::Panel::top("menubar").exact_size(size::MENUBAR).frame(widgets::bar(p.bar)).show(ui, |ui| menubar::show(self, ui)).response.rect;
        if self.show_home && self.home.is_some() {
            // The start screen: the menubar, the rail and the status bar as always, and the start screen between.
            self.regions.status_bar = egui::Panel::bottom("status bar").exact_size(size::STATUS_BAR).frame(widgets::bar(p.status)).show(ui, |ui| status::show(self, ui)).response.rect;
            self.regions.rail = egui::Panel::left("rail").exact_size(size::RAIL).resizable(false).frame(widgets::bar(p.bar)).show(ui, |ui| rail::show(self, ui)).response.rect;
            self.regions.side_panel = None;
            self.regions.left_dock = None;
            self.regions.right_dock = None;
            self.regions.bottom_dock = None;
            let mut home = self.home.take();
            let mut commands = Vec::new();
            egui::CentralPanel::default().frame(egui::Frame::NONE.fill(p.well)).show(ui, |ui| {
                let mut cx = Context { document: None, pointer: None, palette: p, commands: &mut commands, registry: &self.registry };
                if let Some(home) = home.as_mut() {
                    home.ui(ui, &mut cx);
                }
            });
            self.home = home;
            for c in commands {
                self.run(c);
            }
            palette::show(self, &ctx);
            shortcuts::show(self, &ctx);
            settings::show(self, &ctx);
            return std::mem::take(&mut self.out);
        }
        self.regions.options_bar = egui::Panel::top("options bar").exact_size(size::OPTIONS_BAR).frame(widgets::bar(p.bar2)).show(ui, |ui| self.options_bar(ui)).response.rect;
        self.regions.status_bar = egui::Panel::bottom("status bar").exact_size(size::STATUS_BAR).frame(widgets::bar(p.status)).show(ui, |ui| status::show(self, ui)).response.rect;
        self.regions.rail = egui::Panel::left("rail").exact_size(size::RAIL).resizable(false).frame(widgets::bar(p.bar)).show(ui, |ui| rail::show(self, ui)).response.rect;
        self.grips.clear();
        self.drawn.clear();
        self.regions.side_panel = None;
        if self.layout.side.open && !self.layout.hidden && !self.views.is_empty() {
            let width = self.layout.side.width.clamp(layout::SIDE_MIN, (ui.available_width() / 3.0).max(layout::SIDE_MIN));
            let shown = egui::Panel::left("side panel").exact_size(width).resizable(false).frame(widgets::docked(p.panel, p.divider)).show(ui, |ui| rail::side_panel(self, ui));
            let r = shown.response.rect;
            self.regions.side_panel = Some(r);
            self.grips.push((docks::Grip::Side, egui::Rect::from_x_y_ranges(r.right() - 2.0..=r.right() + 2.0, r.y_range())));
        }
        self.regions.left_dock = docks::show(self, ui, Dock::Left);
        self.regions.bottom_dock = docks::show(self, ui, Dock::Bottom);
        self.regions.right_dock = docks::show(self, ui, Dock::Right);
        self.regions.tool_column = egui::Panel::left("tool column").exact_size(size::TOOL_COLUMN).resizable(false).frame(widgets::bar(p.bar)).show(ui, |ui| self.tool_column(ui)).response.rect;
        egui::CentralPanel::default().frame(egui::Frame::NONE.fill(p.well)).show(ui, |ui| self.documents_area(ui));
        self.closes();
        self.confirm(&ctx);
        // Last, so they win over the canvas beside them.
        docks::grips(self, ui);
        docks::flyout(self, &ctx);
        docks::drag(self, &ctx);

        palette::show(self, &ctx);
        shortcuts::show(self, &ctx);
        settings::show(self, &ctx);
        std::mem::take(&mut self.out)
    }

    fn keyboard(&mut self, ctx: &egui::Context) {
        if self.palette.is_some() || self.confirm_close.is_some() || self.shortcuts.as_ref().is_some_and(|s| s.capturing()) || self.settings.as_ref().is_some_and(|s| s.capturing()) {
            return;
        }
        let kind = self.kind();
        let typing = ctx.text_edit_focused();
        let mut pressed = Vec::new();
        // Every shortcut in scope, those needing the most modifiers first, so Ctrl+Alt+Shift+K is not taken as Ctrl+K.
        let mut shortcuts: Vec<(Shortcut, &'static str)> = Vec::new();
        for command in self.registry.all().iter().filter(|c| self.registry.in_scope(c, kind)) {
            if let Some(s) = self.registry.shortcut(command.id).filter(|s| !typing || s.ctrl || s.alt) {
                shortcuts.push((s, command.id));
            }
            if let Some(s) = command.also {
                shortcuts.push((s, command.id));
            }
        }
        shortcuts.sort_by_key(|(s, _)| std::cmp::Reverse(s.modifier_count()));
        ctx.input_mut(|input| {
            for (shortcut, id) in shortcuts {
                if shortcut.consume(input) && !pressed.contains(&id) {
                    pressed.push(id);
                }
            }
        });
        for id in pressed {
            self.run(id);
        }
        menubar::alt_letters(self, ctx);
        // Single keys choose tools, unless a text field has the keyboard.
        if let Some(i) = self.active
            && !typing
        {
            let tools = self.tools(i);
            let chosen = ctx.input_mut(|input| {
                tools.iter().find(|t| t.available && input.consume_key(egui::Modifiers::NONE, t.key)).map(|t| t.id)
            });
            if let Some(tool) = chosen {
                self.documents[i].tool = tool;
            }
        }
    }

    /// A document's tools and then the frame's Hand and Zoom.
    fn tools(&self, index: usize) -> Vec<Tool> {
        let mut tools = self.documents[index].document.tools();
        tools.push(HAND);
        tools.push(ZOOM);
        tools
    }

    fn options_bar(&mut self, ui: &mut egui::Ui) {
        let p = self.theme.palette();
        ui.horizontal_centered(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            if let Some(i) = self.active {
                let tool_id = self.documents[i].tool;
                if let Some(tool) = self.tools(i).into_iter().find(|t| t.id == tool_id) {
                    widgets::icon_label(ui, tool.icon, tool.label, p.bright);
                    widgets::separator(ui, &p);
                    if matches!(tool.id, "hand" | "zoom") {
                        canvas::navigation_options(ui, &mut self.documents[i].view, tool.id, &mut self.scroll_all, &p);
                    }
                    // The document's own options, for any tool, such as a set's cameras.
                    self.documents[i].document.options(ui, tool.id);
                }
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let shortcut = self.registry.shortcut("view.command_palette").map(|s| s.label()).unwrap_or_default();
                if widgets::search_field(ui, "Search commands", &shortcut, &p).clicked() {
                    self.run("view.command_palette");
                }
                if let Some(i) = self.active {
                    widgets::separator(ui, &p);
                    if !self.documents[i].document.view_control(ui) {
                        // The zoom, which opens the zoom presets, as the status bar's does.
                        let field = widgets::field(ui, &format!("{:.1} %", self.documents[i].view.zoom * 100.0), 56.0, &p);
                        widgets::named(&field, egui::WidgetType::ComboBox, true, "Zoom presets");
                        status::zoom_presets(&field, &mut self.documents[i].view, egui::RectAlign::BOTTOM_START);
                        ui.label(egui::RichText::new("Zoom").color(p.muted));
                    }
                }
            });
        });
    }

    fn tool_column(&mut self, ui: &mut egui::Ui) {
        let p = self.theme.palette();
        let Some(i) = self.active else { return };
        ui.vertical_centered(|ui| {
            ui.add_space(4.0);
            ui.spacing_mut().item_spacing.y = 0.0;
            let own = self.documents[i].document.tools().len();
            for (n, tool) in self.tools(i).into_iter().enumerate() {
                if n == own && own > 0 {
                    widgets::rule(ui, 20.0, &p);
                }
                let active = self.documents[i].tool == tool.id;
                let tip = format!("{} ({})", tool.label, tool.key.name());
                let response = widgets::tool_button(ui, tool.icon, active, tool.available, &p);
                response.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::SelectableLabel, tool.available, active, tool.label));
                let response = if tool.available { response.on_hover_text(&tip) } else { response.on_disabled_hover_text(format!("{tip} · {LATER}")) };
                if response.hovered() {
                    self.hint = Some(tip.clone());
                }
                if response.clicked() && tool.available {
                    self.documents[i].tool = tool.id;
                }
            }
        });
    }

}

/// The frame's own commands: the View menu's theme, scale, side panel and canvas zoom, the command
/// palette, and the Keyboard Shortcuts dialog.
fn own_commands() -> Vec<Command> {
    use egui::Key;
    vec![
        Command::new("view.command_palette", "Command Palette…", "View", 0).shortcut(Shortcut::ctrl(Key::K)).also(Shortcut::ctrl_shift(Key::P)).icon("search"),
        Command::new("view.side_panel", "Side Panel", "View", 1).shortcut(Shortcut::ctrl(Key::B)),
        Command::new("view.zoom_in", "Zoom In", "View", 2).shortcut(Shortcut::ctrl(Key::Equals)),
        Command::new("view.zoom_out", "Zoom Out", "View", 2).shortcut(Shortcut::ctrl(Key::Minus)),
        Command::new("view.fit", "Fit on Screen", "View", 2).shortcut(Shortcut::ctrl(Key::Num0)),
        Command::new("view.actual_size", "Actual Size", "View", 2).shortcut(Shortcut::ctrl(Key::Num1)),
        Command::new("view.theme.dark", "Dark", "View", 3).submenu("Theme"),
        Command::new("view.theme.light", "Light", "View", 3).submenu("Theme"),
        Command::new("view.scale.90", "90 %", "View", 4).submenu("UI Scale"),
        Command::new("view.scale.100", "100 %", "View", 4).submenu("UI Scale"),
        Command::new("view.scale.125", "125 %", "View", 4).submenu("UI Scale"),
        Command::new("view.scale.150", "150 %", "View", 4).submenu("UI Scale"),
        Command::new("file.close_document", "Close", "File", 3).shortcut(Shortcut::ctrl(Key::W)),
        Command::new("window.next_document", "Next Document", "Window", 0).shortcut(Shortcut::ctrl(Key::Tab)),
        Command::new("window.previous_document", "Previous Document", "Window", 0).shortcut(Shortcut::ctrl_shift(Key::Tab)),
        // Tab hides the docks and the side panel, as Photoshop's Tab does, unless a text field has the keyboard.
        Command::new("window.hide_panels", "Hide Panels", "Window", 2).shortcut(Shortcut::key(Key::Tab)),
        Command::new("window.reset_layout", "Reset Layout", "Window", 2),
        Command::new("edit.settings", "Settings…", "Edit", 1).shortcut(Shortcut::ctrl(Key::Comma)).icon("settings"),
        Command::new("help.keyboard_shortcuts", "Keyboard Shortcuts", "Help", 0).shortcut(Shortcut::ctrl_alt_shift(Key::K)).icon("key-command"),
    ]
}

/// A registered string that lives as long as the app.
pub fn leak(text: String) -> &'static str {
    Box::leak(text.into_boxed_str())
}
