//! Small path helpers shared by the planner, executor and watcher.

use std::path::{Path, PathBuf};

/// Canonicalizes `path`; if it does not exist, canonicalizes the closest existing ancestor
/// and appends the remaining components. Never fails.
pub fn canonicalize_lossy(path: &Path) -> PathBuf {
    if let Ok(p) = dunce::canonicalize(path) {
        return p;
    }
    let mut tail = Vec::new();
    let mut cur = path;
    while let Some(parent) = cur.parent() {
        if let Some(name) = cur.file_name() {
            tail.push(name.to_owned());
        }
        if let Ok(base) = dunce::canonicalize(parent) {
            let mut out = base;
            for t in tail.iter().rev() {
                out.push(t);
            }
            return out;
        }
        cur = parent;
    }
    path.to_path_buf()
}

/// True if `path` exists without following a final symlink.
pub fn exists_no_follow(path: &Path) -> bool {
    std::fs::symlink_metadata(path).is_ok()
}

/// Returns `dir/stem (n).ext` for the first `n` (starting at 1) where `is_free` is true.
pub fn numbered_alternative(
    path: &Path,
    mut is_free: impl FnMut(&Path) -> bool,
) -> Option<PathBuf> {
    let dir = path.parent().unwrap_or_else(|| Path::new(""));
    let name = path.file_name()?.to_string_lossy().into_owned();
    let (stem, ext) = crate::filter::split_name(&name);
    for n in 1..=9999u32 {
        let candidate = if ext.is_empty() {
            format!("{stem} ({n})")
        } else {
            format!("{stem} ({n}).{ext}")
        };
        let p = dir.join(candidate);
        if is_free(&p) {
            return Some(p);
        }
    }
    None
}

/// Replaces the home directory prefix of `path` with `~` for display.
pub fn display_path(path: &Path, home: Option<&Path>) -> String {
    if let Some(home) = home
        && let Ok(rest) = path.strip_prefix(home)
    {
        if rest.as_os_str().is_empty() {
            return "~".to_owned();
        }
        let sep = std::path::MAIN_SEPARATOR;
        return format!("~{sep}{}", rest.display());
    }
    path.display().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbered() {
        let d = Path::new("d");
        let taken = [d.join("a (1).pdf"), d.join("a (2).pdf")];
        let p = numbered_alternative(&d.join("a.pdf"), |p| !taken.iter().any(|t| t == p)).unwrap();
        assert_eq!(p, d.join("a (3).pdf"));
        let p = numbered_alternative(&d.join("README"), |_| true).unwrap();
        assert_eq!(p, d.join("README (1)"));
    }

    #[test]
    fn lossy_canonicalization_of_missing_paths() {
        let dir = tempfile::tempdir().unwrap();
        let canon = dunce::canonicalize(dir.path()).unwrap();
        let missing = dir.path().join("a").join("b");
        assert_eq!(canonicalize_lossy(&missing), canon.join("a").join("b"));
    }

    #[test]
    fn display_with_tilde() {
        let home = Path::new("/home/u");
        assert_eq!(display_path(Path::new("/home/u"), Some(home)), "~");
        let shown = display_path(&Path::new("/home/u").join("Downloads"), Some(home));
        assert!(shown.starts_with('~') && shown.ends_with("Downloads"));
        assert_eq!(display_path(Path::new("/etc/x"), Some(home)), "/etc/x");
    }
}
