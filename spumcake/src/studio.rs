//! The app without its window: the frame, the scene it shows or the start screen when none is open, the
//! settings and recent lists, and the flows between them. Opening a folder as an untitled scene, adding a
//! folder and setting the library, saving and reopening scene files with their documents and layout, asking
//! before anything unsaved is closed, and keeping the untitled scene so a crash loses nothing. The window, the
//! file dialogs and the viewport are main.rs's; tests drive this directly, answering dialogs themselves.

use crate::documents::{CLIP_KEY, Clip, MASTER_KEY, MasterTimeline, SET_KEY};
use crate::frame::{Frame, LATER};
use crate::scene::{self, Request, Scene, file::SceneFile, settings::Settings};
use crate::{egui, panels, viewport};
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;

/// A file dialog the app shows through the desktop's portal, and the answer it waits for.
#[derive(Clone, Debug, PartialEq)]
pub enum Dialog {
    OpenFolder,
    AddFolder,
    SetLibrary,
    OpenScene,
    /// Saving, where to: the name and folder offered first.
    SaveSceneAs { offered: PathBuf },
}

/// What happens once a scene has closed.
#[derive(Clone, Debug, PartialEq)]
enum After {
    Start,
    Quit,
    OpenFolder(PathBuf),
    OpenFolders(Vec<PathBuf>),
    OpenScene(PathBuf),
}

/// A question the app is asking.
#[derive(Clone, Debug, PartialEq)]
enum Ask {
    /// Save, Don't Save or Cancel, before closing the scene.
    Save(After),
    /// A scene file that could not be opened, and why, offering its folder instead.
    Unreadable { file: PathBuf, why: String, newer: bool },
    /// The untitled scene from a session that did not close, offered back.
    Restore,
}

/// The recent lists, shared with the start screen.
#[derive(Default)]
pub struct Recent {
    pub scenes: Vec<PathBuf>,
    pub folders: Vec<PathBuf>,
}

pub struct Studio {
    pub frame: Frame,
    pub scene: scene::Shared,
    /// Whether a scene is open; with none, the start screen shows.
    pub open: bool,
    pub settings: Settings,
    pub note: Rc<RefCell<Option<String>>>,
    pub recent: Rc<RefCell<Recent>>,
    /// Sets opened since the app last took them, for the viewport.
    pub new_sets: Vec<viewport::Shared>,
    /// A file dialog to show; its answer comes back through `answer`.
    pub dialog: Option<Dialog>,
    /// Set once quitting has asked what it must; the app then closes its window.
    pub exit: bool,
    next_clip: usize,
    ask: Option<Ask>,
    /// What waits for a Save As dialog's answer.
    after_save: Option<After>,
    /// The untitled scene as last kept, so it is written only when it changes.
    kept: String,
    /// What the command line asked to open, waiting while a crashed session's scene is offered back.
    waiting: Option<After>,
    /// The thread that keeps it, so a slow disk never holds a frame up: a drag changes the layout, and so the
    /// kept scene, every frame.
    keeper: Option<(std::sync::mpsc::Sender<Keep>, std::thread::JoinHandle<()>)>,
}

/// What the keeping thread does, in order, so a removal is never overtaken by a write before it.
enum Keep {
    Write(String),
    Remove,
}

fn keeper(path: PathBuf) -> (std::sync::mpsc::Sender<Keep>, std::thread::JoinHandle<()>) {
    let (send, receive) = std::sync::mpsc::channel::<Keep>();
    let thread = std::thread::spawn(move || {
        while let Ok(first) = receive.recv() {
            // Only the latest of what is waiting matters.
            let mut last = first;
            while let Ok(next) = receive.try_recv() {
                last = next;
            }
            match last {
                Keep::Write(text) => {
                    if let Some(folder) = path.parent() {
                        let _ = std::fs::create_dir_all(folder);
                    }
                    let _ = std::fs::write(&path, text);
                }
                Keep::Remove => {
                    let _ = std::fs::remove_file(&path);
                }
            }
        }
    });
    (send, thread)
}

/// The settings folder's file holding the untitled scene, and the mark that a session is running.
fn kept_file() -> PathBuf {
    scene::settings::folder().join(format!("untitled.{}", scene::file::EXTENSION))
}
fn running_mark() -> PathBuf {
    scene::settings::folder().join("running")
}

const NO_SCENE: &str = "Open a folder to start a scene.";
/// The commands that need an open scene.
const SCENE_COMMANDS: [&str; 6] = ["file.new_clip", "file.add_folder", "file.set_library", "file.save_scene", "file.save_scene_as", "file.close_scene"];

impl Studio {
    /// The app as it starts: on `folders` as an untitled scene, or on the start screen, offering back an
    /// untitled scene a session that did not close left behind.
    pub fn new(folders: Vec<PathBuf>) -> Self {
        Self::starting(folders, None)
    }

    /// The app as it starts on what the command line named: folders as an untitled scene, or a scene file.
    /// A crashed session's untitled scene is offered back first, and what was named waits for the answer.
    pub fn starting(folders: Vec<PathBuf>, scene_file: Option<PathBuf>) -> Self {
        let (settings, problem) = Settings::load();
        let note = Rc::new(RefCell::new(problem));
        let scene: scene::Shared = Rc::new(RefCell::new(Scene::default()));
        let recent = Rc::new(RefCell::new(Recent { scenes: settings.recent_scenes.clone(), folders: settings.recent_folders.clone() }));
        let mut frame = crate::frame_for(scene.clone(), note.clone());
        frame.close_all();
        frame.theme = settings.theme;
        frame.scale = settings.ui_scale;
        frame.registry.set_overrides(settings.shortcut_overrides());
        frame.set_home(Box::new(panels::StartScreen::new(scene.clone(), recent.clone())));
        let mut studio = Studio { frame, scene, open: false, settings, note, recent, new_sets: Vec::new(), dialog: None, exit: false, next_clip: 1, ask: None, after_save: None, kept: String::new(), keeper: Some(keeper(kept_file())), waiting: None };
        // A mark left by a session that did not close, beside its untitled scene, offers that scene back.
        let crashed = running_mark().exists() && kept_file().exists();
        let _ = std::fs::create_dir_all(scene::settings::folder());
        let _ = std::fs::write(running_mark(), b"");
        let named = match (scene_file, folders.is_empty()) {
            (Some(file), _) => Some(After::OpenScene(file)),
            (None, false) => Some(After::OpenFolders(folders)),
            (None, true) => None,
        };
        studio.to_start();
        if crashed {
            // Nothing opens, and nothing is kept, until the user has answered.
            studio.waiting = named;
            studio.ask = Some(Ask::Restore);
        } else {
            studio.unkeep();
            if let Some(after) = named {
                studio.finish(after);
            }
        }
        studio
    }

    /// The session closed as it should: its mark goes, and so does the untitled scene kept for a crash.
    pub fn shutdown(&mut self) {
        if !self.open || self.scene.borrow().file.is_some() {
            self.unkeep();
        }
        // Everything the keeper was given is done before the mark goes.
        if let Some((send, thread)) = self.keeper.take() {
            drop(send);
            let _ = thread.join();
        }
        let _ = std::fs::remove_file(running_mark());
    }

    /// The kept untitled scene goes, after anything written before.
    fn unkeep(&mut self) {
        self.kept.clear();
        if let Some((send, _)) = &self.keeper {
            let _ = send.send(Keep::Remove);
        }
    }

    fn to_start(&mut self) {
        self.frame.close_all();
        *self.scene.borrow_mut() = Scene::default();
        self.open = false;
        self.frame.show_home = true;
        self.frame.set_title("");
        self.update_commands();
    }

    fn update_commands(&mut self) {
        for id in SCENE_COMMANDS {
            self.frame.set_disabled(id, if self.open { None } else { Some(NO_SCENE) });
        }
    }

    /// A new untitled scene on these folders, with the master timeline and the default layout.
    pub fn open_untitled(&mut self, folders: Vec<PathBuf>) {
        self.frame.close_all();
        for folder in &folders {
            Settings::remember(&mut self.settings.recent_folders, folder);
        }
        *self.scene.borrow_mut() = Scene::untitled(folders);
        self.frame.reset_layout();
        self.frame.open(Box::new(MasterTimeline { scene: self.scene.clone() }));
        self.next_clip = 1;
        self.open = true;
        self.frame.show_home = false;
        self.update_commands();
        self.save_settings();
    }

    /// The scene as a file keeps it, paths relative to `base`, the file's folder.
    fn scene_file(&self, base: &Path) -> SceneFile {
        let scene = self.scene.borrow();
        let mut documents = self.frame.arrangement();
        for g in &mut documents.groups {
            for key in &mut g.documents {
                if let Some(path) = key.strip_prefix(SET_KEY) {
                    *key = format!("{SET_KEY}{}", scene::file::relative(Path::new(path), base));
                }
            }
        }
        SceneFile {
            format: scene::file::FORMAT,
            folders: scene.folders.iter().map(|f| scene::file::relative(f, base)).collect(),
            library: scene.library.as_ref().map(|l| scene::file::relative(l, base)),
            layout: self.frame.saved_layout(),
            documents,
            master_timeline: Default::default(),
            sessions: Vec::new(),
        }
    }

    /// Writes the scene to `path`, which it is then named for.
    pub fn save_to(&mut self, path: &Path) -> std::io::Result<()> {
        let mut path = path.to_path_buf();
        if path.extension().and_then(|e| e.to_str()) != Some(scene::file::EXTENSION) {
            path.as_mut_os_string().push(format!(".{}", scene::file::EXTENSION));
        }
        let base = path.parent().map(Path::to_path_buf).unwrap_or_default();
        scene::file::write(&path, &self.scene_file(&base))?;
        {
            let mut scene = self.scene.borrow_mut();
            scene.file = Some(path.clone());
            scene.dirty = false;
        }
        Settings::remember(&mut self.settings.recent_scenes, &path);
        self.unkeep();
        self.save_settings();
        Ok(())
    }

    /// Opens a scene file: its folders, library, documents in their groups, and layout. One that cannot be
    /// read says why, and offers to open its folder instead.
    pub fn open_scene_file(&mut self, path: &Path) {
        let file = match scene::file::read(path) {
            Ok(file) => file,
            Err(e) => {
                self.ask = Some(Ask::Unreadable { file: path.to_path_buf(), why: e.to_string(), newer: matches!(e, scene::file::ReadError::Newer(_)) });
                return;
            }
        };
        self.load(&file, path.parent().unwrap_or(Path::new("/")), Some(path.to_path_buf()));
        Settings::remember(&mut self.settings.recent_scenes, path);
        self.save_settings();
    }

    /// Makes the scene what a file says, its paths made whole against `base`.
    fn load(&mut self, file: &SceneFile, base: &Path, saved_as: Option<PathBuf>) {
        self.frame.close_all();
        *self.scene.borrow_mut() = Scene {
            folders: file.folders.iter().map(|f| scene::file::resolve(f, base)).collect(),
            library: file.library.as_ref().map(|l| scene::file::resolve(l, base)),
            file: saved_as,
            dirty: false,
            requests: Vec::new(),
        };
        self.next_clip = 1;
        let mut arrangement = file.documents.clone();
        let mut missing = Vec::new();
        for g in &mut arrangement.groups {
            for key in &mut g.documents {
                if let Some(kept) = key.strip_prefix(SET_KEY) {
                    let path = scene::file::resolve(kept, base);
                    *key = format!("{SET_KEY}{}", path.display());
                    match viewport::SetView::open(path.clone()) {
                        Ok(view) => self.open_set(path, view),
                        Err(_) => missing.push(path.display().to_string()),
                    }
                } else if let Some(title) = key.strip_prefix(CLIP_KEY) {
                    if let Some(n) = title.strip_prefix("Untitled clip ").and_then(|n| n.parse::<usize>().ok()) {
                        self.next_clip = self.next_clip.max(n + 1);
                    }
                    self.frame.open(Box::new(Clip { title: title.to_string(), set: None }));
                } else if key == MASTER_KEY {
                    self.frame.open(Box::new(MasterTimeline { scene: self.scene.clone() }));
                }
            }
        }
        if !self.frame.documents().any(|d| d.key() == MASTER_KEY) {
            self.frame.open(Box::new(MasterTimeline { scene: self.scene.clone() }));
        }
        self.frame.arrange(&arrangement);
        self.frame.set_layout(file.layout.clone());
        if !missing.is_empty() {
            *self.note.borrow_mut() = Some(format!("Not found, so not opened: {}", missing.join(", ")));
        }
        self.open = true;
        self.frame.show_home = false;
        self.update_commands();
    }

    fn open_set(&mut self, path: PathBuf, view: viewport::SetView) {
        let shared = Rc::new(RefCell::new(view));
        self.new_sets.push(shared.clone());
        let title = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        self.frame.open(Box::new(Clip { title, set: Some(shared) }));
    }

    /// Whether closing the scene must ask first: an untitled scene changed since it began, a saved one
    /// changed since it was saved, or unsaved clips.
    fn must_ask(&self) -> bool {
        self.open && (self.scene.borrow().dirty || !self.frame.unsaved_documents().is_empty())
    }

    /// Closes the scene, asking first when anything is unsaved, then does what comes next.
    fn close_then(&mut self, after: After) {
        if !self.open {
            self.finish(after);
        } else if self.must_ask() {
            self.ask = Some(Ask::Save(after));
        } else {
            self.close_now(after);
        }
    }

    /// A saved scene writes its layout without asking, since layout is not work; then everything closes.
    fn close_now(&mut self, after: After) {
        let file = self.scene.borrow().file.clone();
        if let Some(path) = file
            && !self.scene.borrow().dirty
        {
            let base = path.parent().map(Path::to_path_buf).unwrap_or_default();
            if let Err(e) = scene::file::write(&path, &self.scene_file(&base)) {
                *self.note.borrow_mut() = Some(format!("The layout could not be saved ({e})."));
            }
        }
        self.unkeep();
        self.to_start();
        self.finish(after);
    }

    fn finish(&mut self, after: After) {
        match after {
            After::Start => {}
            After::Quit => self.exit = true,
            After::OpenFolder(path) => self.open_untitled(vec![path]),
            After::OpenFolders(paths) => self.open_untitled(paths),
            After::OpenScene(path) => self.open_scene_file(&path),
        }
    }

    /// Saves, asking where when the scene has no file yet; then closes and does what comes next.
    fn save_then(&mut self, after: Option<After>) {
        let file = self.scene.borrow().file.clone();
        match file {
            Some(path) => match self.save_to(&path) {
                Ok(()) => {
                    if let Some(after) = after {
                        self.close_now(after);
                    }
                }
                Err(e) => *self.note.borrow_mut() = Some(format!("The scene could not be saved ({e}).")),
            },
            None => {
                self.after_save = after;
                self.dialog = Some(Dialog::SaveSceneAs { offered: self.offered_file() });
            }
        }
    }

    /// Where an untitled scene is first offered to be saved: in its first folder, named for it, as VS Code
    /// offers a workspace file.
    fn offered_file(&self) -> PathBuf {
        let folder = self.scene.borrow().folders.first().cloned().unwrap_or_else(|| PathBuf::from(std::env::var_os("HOME").unwrap_or_default()));
        let name = folder.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or("Untitled scene".into());
        folder.join(format!("{name}.{}", scene::file::EXTENSION))
    }

    /// A file dialog's answer: a path, or none when the user cancelled.
    pub fn answer(&mut self, dialog: Dialog, path: Option<PathBuf>) {
        let Some(path) = path else {
            // Cancelling Save As also cancels the close it was for.
            self.after_save = None;
            return;
        };
        match dialog {
            Dialog::OpenFolder => self.close_then(After::OpenFolder(path)),
            Dialog::OpenScene => self.close_then(After::OpenScene(path)),
            Dialog::AddFolder => {
                let mut scene = self.scene.borrow_mut();
                if !scene.folders.contains(&path) {
                    scene.folders.push(path.clone());
                    scene.dirty = true;
                }
                drop(scene);
                Settings::remember(&mut self.settings.recent_folders, &path);
                self.save_settings();
            }
            Dialog::SetLibrary => {
                let mut scene = self.scene.borrow_mut();
                scene.library = Some(path);
                scene.dirty = true;
            }
            Dialog::SaveSceneAs { .. } => match self.save_to(&path) {
                Ok(()) => {
                    if let Some(after) = self.after_save.take() {
                        self.close_now(after);
                    }
                }
                Err(e) => *self.note.borrow_mut() = Some(format!("The scene could not be saved ({e}).")),
            },
        }
    }

    /// Runs the app's own commands, returning those that are the window's.
    fn command(&mut self, id: &'static str) -> Option<&'static str> {
        match id {
            "file.new_clip" => {
                let clip = Clip::untitled(self.next_clip);
                self.next_clip += 1;
                self.frame.open(Box::new(clip));
            }
            "file.open_folder" => self.dialog = Some(Dialog::OpenFolder),
            "file.open_scene" => self.dialog = Some(Dialog::OpenScene),
            "file.add_folder" => self.dialog = Some(Dialog::AddFolder),
            "file.set_library" => self.dialog = Some(Dialog::SetLibrary),
            "file.save_scene" => self.save_then(None),
            "file.save_scene_as" => {
                let file = self.scene.borrow().file.clone();
                self.after_save = None;
                self.dialog = Some(Dialog::SaveSceneAs { offered: file.unwrap_or_else(|| self.offered_file()) });
            }
            "file.close_scene" => self.close_then(After::Start),
            "file.quit" | "window.close" => self.quit(),
            other => return Some(other),
        }
        None
    }

    /// Quitting: the scene closes, asking first when anything is unsaved, and then the app exits.
    pub fn quit(&mut self) {
        if self.ask.is_none() {
            self.close_then(After::Quit);
        }
    }

    /// One frame: the frame drawn, the app's commands and the views' requests run, any question asked, the
    /// untitled scene kept, and settings saved when they changed. Returns the window's commands.
    pub fn show(&mut self, ctx: &egui::Context) -> Vec<&'static str> {
        let title = if self.open { self.scene.borrow().name() } else { String::new() };
        self.frame.set_title(&title);
        let out = self.frame.show_window(ctx);
        let mut window = Vec::new();
        for id in out {
            if let Some(id) = self.command(id) {
                window.push(id);
            }
        }
        let requests = std::mem::take(&mut self.scene.borrow_mut().requests);
        for request in requests {
            match request {
                Request::Open(path) if matches!(path.extension().and_then(|e| e.to_str()), Some("glb" | "gltf")) => match viewport::SetView::open(path.clone()) {
                    Ok(view) => self.open_set(path, view),
                    Err(e) => *self.note.borrow_mut() = Some(e),
                },
                Request::Open(path) if path.extension().and_then(|e| e.to_str()) == Some(scene::file::EXTENSION) => self.close_then(After::OpenScene(path)),
                Request::Open(_) => *self.note.borrow_mut() = Some("Only glTF sets open in 0.2.".into()),
                Request::RemoveFolder(folder) => self.scene.borrow_mut().remove_folder(&folder),
                Request::Reveal(path) => {
                    let folder = if path.is_dir() { path } else { path.parent().map(PathBuf::from).unwrap_or(path) };
                    let _ = std::process::Command::new("xdg-open").arg(folder).spawn();
                }
                Request::OpenFolder(path) => self.close_then(After::OpenFolder(path)),
                Request::OpenScene(path) => self.close_then(After::OpenScene(path)),
            }
        }
        self.asking(ctx);
        self.keep_untitled();
        if self.frame.take_settings_changed() {
            self.save_settings();
        }
        window
    }

    fn save_settings(&mut self) {
        self.settings.theme = self.frame.theme;
        self.settings.ui_scale = self.frame.scale;
        self.settings.set_shortcut_overrides(self.frame.registry.overrides());
        *self.recent.borrow_mut() = Recent { scenes: self.settings.recent_scenes.clone(), folders: self.settings.recent_folders.clone() };
        if let Err(e) = self.settings.save() {
            *self.note.borrow_mut() = Some(format!("Settings could not be saved ({e})."));
        }
    }

    /// The untitled scene, kept in the settings folder whenever it changes, so a crash loses nothing.
    fn keep_untitled(&mut self) {
        // While a crashed session's scene is offered back, the kept file is that scene's.
        if !self.open || self.scene.borrow().file.is_some() || self.ask == Some(Ask::Restore) {
            return;
        }
        let text = serde_json::to_string_pretty(&self.scene_file(Path::new("/"))).unwrap_or_default();
        if text != self.kept
            && let Some((send, _)) = &self.keeper
        {
            let _ = send.send(Keep::Write(text.clone()));
            self.kept = text;
        }
    }

    /// Whether a question is being asked.
    pub fn asking_now(&self) -> bool {
        self.ask.is_some()
    }

    fn asking(&mut self, ctx: &egui::Context) {
        let Some(ask) = self.ask.clone() else { return };
        let p = self.frame.theme.palette();
        let mut answer: Option<u8> = None;
        egui::Modal::new(egui::Id::new("studio ask")).frame(egui::Frame::window(&ctx.global_style()).fill(p.panel)).show(ctx, |ui| {
            ui.set_width(420.0);
            let line = |ui: &mut egui::Ui, text: String, color| ui.label(egui::RichText::new(text).color(color));
            match &ask {
                Ask::Save(_) => {
                    let name = self.scene.borrow().name();
                    let clips: Vec<String> = self.frame.unsaved_documents().iter().filter_map(|&i| self.frame.documents().nth(i).map(|d| d.title())).collect();
                    let scene_changed = self.scene.borrow().dirty;
                    line(ui, if scene_changed { format!("Save changes to “{name}” before closing?") } else { format!("Close “{name}” with unsaved clips?") }, p.bright);
                    ui.add_space(4.0);
                    if !clips.is_empty() {
                        line(ui, format!("Unsaved, and lost if closed: {}. Saving clips arrives in a later version.", clips.join(", ")), p.muted);
                    } else {
                        line(ui, "Your changes are lost if you don't save them.".into(), p.muted);
                    }
                    ui.add_space(12.0);
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button("Cancel").clicked() {
                            answer = Some(0);
                        }
                        if ui.button("Don't Save").clicked() {
                            answer = Some(1);
                        }
                        if ui.add_enabled(scene_changed, egui::Button::new("Save")).on_disabled_hover_text(format!("Saving a clip · {LATER}")).clicked() {
                            answer = Some(2);
                        }
                    });
                }
                Ask::Unreadable { file, why, newer } => {
                    let name = file.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                    line(ui, format!("“{name}” cannot be opened: {why}."), p.bright);
                    ui.add_space(12.0);
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button("Cancel").clicked() {
                            answer = Some(0);
                        }
                        // A newer file opens nothing; one that cannot be read offers its folder instead.
                        if !newer && ui.button("Open Its Folder").clicked() {
                            answer = Some(1);
                        }
                    });
                }
                Ask::Restore => {
                    line(ui, "Spumcake for Desktop closed without saving its untitled scene.".into(), p.bright);
                    ui.add_space(4.0);
                    line(ui, "Restore it as it was?".into(), p.muted);
                    ui.add_space(12.0);
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button("Don't Restore").clicked() {
                            answer = Some(0);
                        }
                        if ui.button("Restore").clicked() {
                            answer = Some(1);
                        }
                    });
                }
            }
        });
        // Esc cancels a question, but never throws away a crashed session's scene: that needs Don't Restore.
        if answer.is_none() && ask != Ask::Restore && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
            answer = Some(0);
        }
        let Some(answer) = answer else { return };
        self.ask = None;
        match (ask, answer) {
            (Ask::Save(_), 0) => {}
            (Ask::Save(after), 1) => self.close_now(after),
            (Ask::Save(after), _) => self.save_then(Some(after)),
            (Ask::Unreadable { file, .. }, 1) => {
                if let Some(folder) = file.parent() {
                    self.close_then(After::OpenFolder(folder.to_path_buf()));
                }
            }
            (Ask::Unreadable { .. }, _) => {}
            (Ask::Restore, 1) => {
                self.waiting = None;
                match scene::file::read(&kept_file()) {
                    Ok(file) => {
                        self.load(&file, Path::new("/"), None);
                        // Restored, it is still unsaved work.
                        self.scene.borrow_mut().dirty = true;
                    }
                    Err(e) => *self.note.borrow_mut() = Some(format!("The untitled scene could not be restored ({e}).")),
                }
            }
            (Ask::Restore, _) => {
                self.unkeep();
                if let Some(after) = self.waiting.take() {
                    self.finish(after);
                }
            }
        }
    }
}

/// A recent row's place, as the start screen shows it: its folder, with the home folder as ~.
pub fn place(path: &Path) -> String {
    let parent = path.parent().map(|p| p.display().to_string()).unwrap_or_default();
    match std::env::var("HOME") {
        Ok(home) if !home.is_empty() && parent.starts_with(&home) => format!("~{}", &parent[home.len()..]),
        _ => parent,
    }
}
