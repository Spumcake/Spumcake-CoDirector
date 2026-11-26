//! The scene file, `<name>.spumcake-scene`: JSON an agent app can read, as systems.md sets it. Its format
//! version, its folders and library relative to the file, the layout, the open documents by key, the master
//! timeline (empty tracks in 0.2), and the sessions (none in 0.2).

use crate::frame::{Arrangement, layout::Layout};
use serde::{Deserialize, Serialize};
use std::path::{Component, Path, PathBuf};

/// The format this version writes; a file from a newer one says so and opens nothing.
pub const FORMAT: u32 = 1;
pub const EXTENSION: &str = "spumcake-scene";

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SceneFile {
    pub format: u32,
    /// Relative to the file's folder, or absolute where no relative path reaches them.
    pub folders: Vec<String>,
    pub library: Option<String>,
    pub layout: Layout,
    /// The open documents, by key: "master timeline", "clip:<title>", or "set:<path>".
    pub documents: Arrangement,
    pub master_timeline: MasterTimeline,
    #[serde(default)]
    pub sessions: Vec<serde_json::Value>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct MasterTimeline {
    pub tracks: Vec<serde_json::Value>,
}

/// A path as the file keeps it: relative to `base` where it can be.
pub fn relative(path: &Path, base: &Path) -> String {
    let (path, base) = (normal(path), normal(base));
    let shared = path.components().zip(base.components()).take_while(|(a, b)| a == b).count();
    // Only below a shared root other than `/` is a relative path useful.
    if shared <= 1 {
        return path.display().to_string();
    }
    let mut out = PathBuf::new();
    for _ in base.components().skip(shared) {
        out.push("..");
    }
    for c in path.components().skip(shared) {
        out.push(c);
    }
    if out.as_os_str().is_empty() { ".".into() } else { out.display().to_string() }
}

/// A path the file keeps, made whole again against the file's folder.
pub fn resolve(kept: &str, base: &Path) -> PathBuf {
    let p = Path::new(kept);
    normal(&if p.is_absolute() { p.to_path_buf() } else { base.join(p) })
}

/// `..` and `.` taken out, without touching the disk, so a folder that has gone still resolves.
fn normal(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for c in path.components() {
        match c {
            Component::ParentDir => {
                out.pop();
            }
            Component::CurDir => {}
            other => out.push(other),
        }
    }
    out
}

/// Why a scene file could not be opened.
#[derive(Debug, PartialEq)]
pub enum ReadError {
    Unreadable(String),
    Newer(u32),
}

impl std::fmt::Display for ReadError {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            ReadError::Unreadable(why) => write!(f, "it could not be read ({why})"),
            ReadError::Newer(format) => write!(f, "it was saved by a newer Spumcake for Desktop (format {format}); this one reads format {FORMAT}"),
        }
    }
}

pub fn read(path: &Path) -> Result<SceneFile, ReadError> {
    let text = std::fs::read_to_string(path).map_err(|e| ReadError::Unreadable(e.to_string()))?;
    // The format first, so a newer file says so rather than failing on a field it adds.
    let value: serde_json::Value = serde_json::from_str(&text).map_err(|e| ReadError::Unreadable(e.to_string()))?;
    let format = value.get("format").and_then(|f| f.as_u64()).unwrap_or(0) as u32;
    if format > FORMAT {
        return Err(ReadError::Newer(format));
    }
    serde_json::from_value(value).map_err(|e| ReadError::Unreadable(e.to_string()))
}

/// Writes the file whole or not at all.
pub fn write(path: &Path, file: &SceneFile) -> std::io::Result<()> {
    let text = serde_json::to_string_pretty(file).expect("a scene file serializes");
    let temporary = path.with_extension(format!("{EXTENSION}.new"));
    std::fs::write(&temporary, text)?;
    std::fs::rename(temporary, path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_are_kept_relative_to_the_file() {
        let base = Path::new("/home/a/films/diner");
        assert_eq!(relative(Path::new("/home/a/films/diner/library"), base), "library");
        assert_eq!(relative(Path::new("/home/a/films/harbor"), base), "../harbor");
        assert_eq!(relative(base, base), ".");
        assert_eq!(resolve("../harbor", base), PathBuf::from("/home/a/films/harbor"));
        assert_eq!(resolve(".", base), PathBuf::from("/home/a/films/diner"));
        assert_eq!(relative(Path::new("/mnt/other"), base), "/mnt/other");
    }
}
