//! Moving files to the recycle bin, behind a trait so tests never touch the real one.

use std::io;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// Something that can take a file away "recoverably".
pub trait TrashBackend: Send + Sync {
    /// Moves `path` to the trash.
    fn trash(&self, path: &Path) -> io::Result<()>;
    /// Short description for messages, e.g. "system trash".
    fn describe(&self) -> String;
}

/// The operating system's recycle bin / trash (via the `trash` crate).
#[derive(Debug, Default, Clone, Copy)]
pub struct SystemTrash;

impl TrashBackend for SystemTrash {
    fn trash(&self, path: &Path) -> io::Result<()> {
        trash::delete(path).map_err(|e| io::Error::other(e.to_string()))
    }
    fn describe(&self) -> String {
        "system trash".to_owned()
    }
}

/// A "trash" that moves files into a plain folder. Used by tests (and handy for
/// experiments) so the real recycle bin is never touched.
#[derive(Debug)]
pub struct FolderTrash {
    dir: PathBuf,
    items: Mutex<Vec<(PathBuf, PathBuf)>>,
}

impl FolderTrash {
    /// Creates the backend; `dir` is created on first use.
    pub fn new(dir: impl Into<PathBuf>) -> Self {
        FolderTrash {
            dir: dir.into(),
            items: Mutex::new(Vec::new()),
        }
    }

    /// `(original path, path inside the trash folder)` of everything trashed so far.
    pub fn items(&self) -> Vec<(PathBuf, PathBuf)> {
        self.items.lock().map(|v| v.clone()).unwrap_or_default()
    }
}

impl TrashBackend for FolderTrash {
    fn trash(&self, path: &Path) -> io::Result<()> {
        std::fs::create_dir_all(&self.dir)?;
        let name = path
            .file_name()
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "path has no file name"))?;
        let mut target = self.dir.join(name);
        if crate::paths::exists_no_follow(&target) {
            target =
                crate::paths::numbered_alternative(&target, |p| !crate::paths::exists_no_follow(p))
                    .ok_or_else(|| io::Error::other("trash folder is full"))?;
        }
        crate::exec::move_file(path, &target)?;
        if let Ok(mut items) = self.items.lock() {
            items.push((path.to_path_buf(), target));
        }
        Ok(())
    }
    fn describe(&self) -> String {
        format!("trash folder {}", self.dir.display())
    }
}
