//! The side panel's views: the Explorer, the scene's folders as trees; the Library; and the views whose
//! features arrive later, each one muted line.

use crate::egui;
use crate::frame::{Context, Shortcut, SideView, tokens::size, widgets};
use crate::scene::{self, Request};
use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::{Duration, Instant};

type Listing = Rc<[(PathBuf, bool)]>;

/// How long a folder's listing is kept before it is read again, so changes on disk show within it.
const REFRESH: Duration = Duration::from_secs(2);

/// Folder listings, read at most once per `REFRESH` rather than every frame.
#[derive(Default)]
struct Listings(HashMap<PathBuf, (Instant, Listing)>);

impl Listings {
    fn get(&mut self, folder: &Path) -> Listing {
        if let Some((at, listing)) = self.0.get(folder)
            && at.elapsed() < REFRESH
        {
            return listing.clone();
        }
        let listing: Listing = entries(folder).into();
        self.0.insert(folder.to_path_buf(), (Instant::now(), listing.clone()));
        listing
    }

    fn forget(&mut self, folder: &Path) {
        self.0.remove(folder);
    }
}

/// A folder's entries: folders first, then files, each by name ignoring case; `.git` left out.
pub fn entries(folder: &Path) -> Vec<(PathBuf, bool)> {
    let Ok(read) = std::fs::read_dir(folder) else { return Vec::new() };
    let mut list: Vec<(PathBuf, bool)> = read
        .filter_map(|e| e.ok())
        .filter(|e| e.file_name() != ".git")
        .map(|e| {
            let path = e.path();
            // The listing says which entries are folders; only a link needs a look at what it points to.
            let dir = match e.file_type() {
                Ok(t) if t.is_symlink() => path.is_dir(),
                Ok(t) => t.is_dir(),
                Err(_) => path.is_dir(),
            };
            (path, dir)
        })
        .collect();
    list.sort_by(|(a, ad), (b, bd)| bd.cmp(ad).then_with(|| name(a).to_lowercase().cmp(&name(b).to_lowercase())));
    list
}

fn name(path: &Path) -> String {
    path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| path.display().to_string())
}

fn file_icon(path: &Path) -> &'static str {
    match path.extension().and_then(|e| e.to_str()).map(|e| e.to_lowercase()).as_deref() {
        Some("glb" | "gltf") => "box-3d-point",
        Some("png" | "jpg" | "jpeg" | "webp") => "media-image",
        Some("mp4" | "mov" | "webm" | "mkv") => "media-video",
        Some("wav" | "mp3" | "flac" | "ogg") => "sound-high",
        _ => "page",
    }
}

pub struct Explorer {
    scene: scene::Shared,
    /// Open folders, by root and path: a folder that is also a root of its own, or under two roots, opens and
    /// is named in each place on its own.
    open: BTreeSet<(PathBuf, PathBuf)>,
    seen: BTreeSet<PathBuf>,
    selected: Option<PathBuf>,
    listings: Listings,
}

impl Explorer {
    pub fn new(scene: scene::Shared) -> Self {
        Self { scene, open: BTreeSet::new(), seen: BTreeSet::new(), selected: None, listings: Listings::default() }
    }

    fn tree(&mut self, ui: &mut egui::Ui, root: &Path, folder: &Path, depth: usize, cx: &Context) {
        for (path, dir) in self.listings.get(folder).iter() {
            let (path, dir) = (path.clone(), *dir);
            let key = (root.to_path_buf(), path.clone());
            let open = dir && self.open.contains(&key);
            let icon = if dir { "folder" } else { file_icon(&path) };
            let id = ui.id().with(("explorer row", root, &path));
            if let Some(row) = widgets::list_row(ui, id, depth as f32 * 12.0, dir.then_some(open), icon, &name(&path), self.selected.as_ref() == Some(&path), &cx.palette) {
                if row.clicked() {
                    self.selected = Some(path.clone());
                    if dir && !self.open.remove(&key) {
                        // A folder opened is read afresh.
                        self.listings.forget(&path);
                        self.open.insert(key);
                    }
                }
                if row.double_clicked() && !dir {
                    self.scene.borrow_mut().requests.push(Request::Open(path.clone()));
                }
                self.context_menu(&row, &path, false);
            }
            if open {
                self.tree(ui, root, &path, depth + 1, cx);
            }
        }
    }

    fn context_menu(&self, row: &egui::Response, path: &Path, root: bool) {
        row.context_menu(|ui| {
            if ui.add(egui::Button::new("Show in File Manager").min_size(egui::vec2(0.0, size::ROW))).clicked() {
                self.scene.borrow_mut().requests.push(Request::Reveal(path.to_path_buf()));
            }
            if ui.add(egui::Button::new("Copy Path").min_size(egui::vec2(0.0, size::ROW))).clicked() {
                ui.ctx().copy_text(path.display().to_string());
            }
            if root {
                ui.separator();
                if ui.add(egui::Button::new("Remove Folder from Scene").min_size(egui::vec2(0.0, size::ROW))).clicked() {
                    self.scene.borrow_mut().requests.push(Request::RemoveFolder(path.to_path_buf()));
                }
            }
        });
    }
}

impl SideView for Explorer {
    fn id(&self) -> &'static str {
        "explorer"
    }
    fn title(&self) -> &'static str {
        "Explorer"
    }
    fn icon(&self) -> &'static str {
        "multiple-pages"
    }
    fn shortcut(&self) -> Option<Shortcut> {
        Some(Shortcut::ctrl_shift(egui::Key::E))
    }
    /// Collapse folders closes every folder but the scene's roots; Add Folder to Scene… asks for a folder.
    fn actions(&mut self, ui: &mut egui::Ui, cx: &mut Context) {
        let p = cx.palette;
        let collapse = widgets::icon_button(ui, "collapse", false, &p);
        widgets::named(&collapse, egui::WidgetType::Button, true, "Collapse folders");
        if collapse.on_hover_text("Collapse folders").clicked() {
            let roots = self.scene.borrow().folders.clone();
            self.open.retain(|(root, path)| root == path && roots.contains(path));
        }
        let add = widgets::icon_button(ui, "folder-plus", false, &p);
        widgets::named(&add, egui::WidgetType::Button, true, "Add Folder to Scene…");
        if add.on_hover_text("Add Folder to Scene…").clicked() {
            cx.commands.push("file.add_folder");
        }
    }
    fn ui(&mut self, ui: &mut egui::Ui, cx: &mut Context) {
        let p = cx.palette;
        let folders = self.scene.borrow().folders.clone();
        if folders.is_empty() {
            widgets::muted_line(ui, "No folder is open.", &p);
            return;
        }
        ui.spacing_mut().item_spacing.y = 0.0;
        for root in folders {
            // A root opens the first time it is seen.
            let key = (root.clone(), root.clone());
            if self.seen.insert(root.clone()) {
                self.open.insert(key.clone());
            }
            let open = self.open.contains(&key);
            let missing = !root.is_dir();
            let label = if missing { format!("{} · missing", name(&root).to_uppercase()) } else { name(&root).to_uppercase() };
            let (rect, row) = ui.allocate_exact_size(egui::vec2(ui.available_width(), size::ROW), egui::Sense::click());
            widgets::named(&row, egui::WidgetType::SelectableLabel, true, &label);
            ui.painter().rect_filled(rect, 0.0, p.section);
            ui.painter().hline(rect.x_range(), rect.bottom() - 0.5, egui::Stroke::new(1.0, p.divider));
            widgets::icon_glyph(ui.painter(), rect.left_center() + egui::vec2(12.0, 0.0), if open { "nav-arrow-down" } else { "nav-arrow-right" }, 10.0, p.muted);
            let color = if missing { p.dim } else { p.text };
            ui.painter().text(rect.left_center() + egui::vec2(22.0, 0.0), egui::Align2::LEFT_CENTER, label, egui::FontId::proportional(size::SMALL_TEXT).clone(), color);
            if row.clicked() && !self.open.remove(&key) {
                self.open.insert(key);
            }
            self.context_menu(&row, &root, true);
            if open && !missing {
                self.tree(ui, &root, &root, 0, cx);
            }
        }
    }
}

/// The library folder's top level, or one line and the action that sets it.
pub struct Library {
    scene: scene::Shared,
    listings: Listings,
}

impl Library {
    pub fn new(scene: scene::Shared) -> Self {
        Self { scene, listings: Listings::default() }
    }
}

impl SideView for Library {
    fn id(&self) -> &'static str {
        "library"
    }
    fn title(&self) -> &'static str {
        "Library"
    }
    fn icon(&self) -> &'static str {
        "book-stack"
    }
    fn ui(&mut self, ui: &mut egui::Ui, cx: &mut Context) {
        let p = cx.palette;
        let library = self.scene.borrow().library.clone();
        match library {
            None => {
                widgets::muted_line(ui, "No library folder.", &p);
                ui.horizontal(|ui| {
                    ui.add_space(8.0);
                    if ui.add(egui::Button::new("Set Library Folder…").min_size(egui::vec2(0.0, size::CONTROL))).clicked() {
                        cx.commands.push("file.set_library");
                    }
                });
            }
            Some(folder) => {
                ui.spacing_mut().item_spacing.y = 0.0;
                for (path, dir) in self.listings.get(&folder).iter() {
                    let id = ui.id().with(("library row", path));
                    widgets::list_row(ui, id, 0.0, None, if *dir { "folder" } else { file_icon(path) }, &name(path), false, &p);
                }
            }
        }
    }
}

/// A side view whose feature arrives later: one muted line.
pub struct Placeholder {
    pub id: &'static str,
    pub title: &'static str,
    pub icon: &'static str,
    pub line: &'static str,
}

impl SideView for Placeholder {
    fn id(&self) -> &'static str {
        self.id
    }
    fn title(&self) -> &'static str {
        self.title
    }
    fn icon(&self) -> &'static str {
        self.icon
    }
    fn ui(&mut self, ui: &mut egui::Ui, cx: &mut Context) {
        widgets::muted_line(ui, self.line, &cx.palette);
    }
}
