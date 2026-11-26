//! The open scene: its folders, its library folder, and its file once saved. The Explorer, the Library and
//! the documents read it; the app changes it, and saves it as a scene file.

pub mod file;
pub mod settings;

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;

/// Something a view asks the app to do.
#[derive(Clone, Debug, PartialEq)]
pub enum Request {
    /// Open a file: a glTF set opens in a clip.
    Open(PathBuf),
    RemoveFolder(PathBuf),
    /// Show a folder or a file's folder in the file manager.
    Reveal(PathBuf),
    /// From the start screen's recent lists.
    OpenFolder(PathBuf),
    OpenScene(PathBuf),
}

#[derive(Default)]
pub struct Scene {
    pub folders: Vec<PathBuf>,
    pub library: Option<PathBuf>,
    /// The scene file, once saved.
    pub file: Option<PathBuf>,
    /// Whether the scene has changed since it was saved.
    pub dirty: bool,
    pub requests: Vec<Request>,
}

impl Scene {
    pub fn name(&self) -> String {
        match &self.file {
            Some(file) => file.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default(),
            None => "Untitled scene".to_string(),
        }
    }

    pub fn untitled(folders: Vec<PathBuf>) -> Self {
        Self { folders, ..Self::default() }
    }

    pub fn remove_folder(&mut self, folder: &Path) {
        let before = self.folders.len();
        self.folders.retain(|f| f != folder);
        if self.folders.len() != before {
            self.dirty = true;
        }
    }
}

pub type Shared = Rc<RefCell<Scene>>;
