//! File metadata snapshot and the filters a rule can apply to it.

use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use globset::GlobMatcher;
use regex::Regex;
use serde::{Deserialize, Serialize};

use crate::kind::FileKind;

/// Which file date a rule looks at for age filters and date placeholders.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DateField {
    /// Last modification time (always available).
    #[default]
    Modified,
    /// Creation ("birth") time. Not available on every file system; when missing,
    /// age filters do not match and templates fall back to the modified time.
    Created,
}

/// A snapshot of the information neatly needs about one file.
#[derive(Debug, Clone)]
pub struct FileInfo {
    /// Full path of the file.
    pub path: PathBuf,
    /// File name including extension.
    pub file_name: String,
    /// File name without the last extension.
    pub stem: String,
    /// Last extension without the dot, as written (may be empty).
    pub ext: String,
    /// Size in bytes.
    pub size: u64,
    /// Modification time.
    pub modified: Option<SystemTime>,
    /// Creation time, if the platform and file system provide it.
    pub created: Option<SystemTime>,
}

impl FileInfo {
    /// Reads metadata for `path` without following symlinks.
    ///
    /// Returns `Ok(None)` if the path is not a regular file (directories, symlinks,
    /// sockets, ...) or its name is not valid UTF-8.
    pub fn from_path(path: &Path) -> io::Result<Option<FileInfo>> {
        let meta = std::fs::symlink_metadata(path)?;
        if !meta.file_type().is_file() {
            return Ok(None);
        }
        let Some(file_name) = path.file_name().and_then(|n| n.to_str()) else {
            return Ok(None);
        };
        Ok(Some(FileInfo::from_parts(
            path.to_path_buf(),
            file_name,
            meta.len(),
            meta.modified().ok(),
            meta.created().ok(),
        )))
    }

    /// Builds a `FileInfo` from explicit values (useful for tests and previews).
    pub fn from_parts(
        path: PathBuf,
        file_name: &str,
        size: u64,
        modified: Option<SystemTime>,
        created: Option<SystemTime>,
    ) -> FileInfo {
        let (stem, ext) = split_name(file_name);
        FileInfo {
            path,
            file_name: file_name.to_owned(),
            stem: stem.to_owned(),
            ext: ext.to_owned(),
            size,
            modified,
            created,
        }
    }

    /// The kind group of the file, from its extension.
    pub fn kind(&self) -> Option<FileKind> {
        FileKind::from_extension(&self.ext)
    }

    /// The date selected by `field`.
    pub fn date(&self, field: DateField) -> Option<SystemTime> {
        match field {
            DateField::Modified => self.modified,
            DateField::Created => self.created,
        }
    }
}

/// Splits `name` into (stem, extension). Leading-dot names such as `.bashrc` have no extension.
pub fn split_name(name: &str) -> (&str, &str) {
    match name.rfind('.') {
        Some(0) | None => (name, ""),
        Some(i) if i == name.len() - 1 => (name, ""),
        Some(i) => (&name[..i], &name[i + 1..]),
    }
}

/// Compiled filters of a rule. All configured filters must match (logical AND).
/// Within `extensions` and within `kinds`, any entry may match (logical OR).
#[derive(Debug, Clone, Default)]
pub struct Filters {
    /// Lower-case extensions without the leading dot; may contain dots (`tar.gz`).
    pub extensions: Vec<String>,
    /// Case-insensitive glob on the file name.
    pub name_glob: Option<GlobMatcher>,
    /// Regular expression searched in the file name.
    pub name_regex: Option<Regex>,
    /// Minimum size in bytes (inclusive).
    pub size_min: Option<u64>,
    /// Maximum size in bytes (inclusive).
    pub size_max: Option<u64>,
    /// File must be at least this old.
    pub older_than: Option<Duration>,
    /// File must be younger than this.
    pub newer_than: Option<Duration>,
    /// Which date the age filters use.
    pub date_field: DateField,
    /// Kind groups.
    pub kinds: Vec<FileKind>,
}

impl Filters {
    /// Returns true if `file` passes every configured filter, evaluated at time `now`.
    pub fn matches(&self, file: &FileInfo, now: SystemTime) -> bool {
        if !self.extensions.is_empty() {
            let lower = file.file_name.to_lowercase();
            let ok = self
                .extensions
                .iter()
                .any(|e| lower.len() > e.len() + 1 && lower.ends_with(&format!(".{e}")));
            if !ok {
                return false;
            }
        }
        if !self.kinds.is_empty() {
            match file.kind() {
                Some(k) if self.kinds.contains(&k) => {}
                _ => return false,
            }
        }
        if let Some(g) = &self.name_glob
            && !g.is_match(&file.file_name)
        {
            return false;
        }
        if let Some(r) = &self.name_regex
            && !r.is_match(&file.file_name)
        {
            return false;
        }
        if let Some(min) = self.size_min
            && file.size < min
        {
            return false;
        }
        if let Some(max) = self.size_max
            && file.size > max
        {
            return false;
        }
        if self.older_than.is_some() || self.newer_than.is_some() {
            let Some(date) = file.date(self.date_field) else {
                return false;
            };
            // Files dated in the future count as brand new.
            let age = now.duration_since(date).unwrap_or(Duration::ZERO);
            if let Some(min_age) = self.older_than
                && age < min_age
            {
                return false;
            }
            if let Some(max_age) = self.newer_than
                && age >= max_age
            {
                return false;
            }
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use globset::GlobBuilder;

    const DAY: Duration = Duration::from_secs(86_400);

    fn now() -> SystemTime {
        SystemTime::UNIX_EPOCH + Duration::from_secs(1_800_000_000)
    }

    fn file(name: &str, size: u64, age_days: u64) -> FileInfo {
        let t = now() - DAY * age_days as u32;
        FileInfo::from_parts(PathBuf::from(name), name, size, Some(t), Some(t))
    }

    fn glob(p: &str) -> GlobMatcher {
        GlobBuilder::new(p)
            .case_insensitive(true)
            .build()
            .unwrap()
            .compile_matcher()
    }

    #[test]
    fn split_names() {
        assert_eq!(split_name("a.pdf"), ("a", "pdf"));
        assert_eq!(split_name("a.tar.gz"), ("a.tar", "gz"));
        assert_eq!(split_name(".bashrc"), (".bashrc", ""));
        assert_eq!(split_name("README"), ("README", ""));
        assert_eq!(split_name("weird."), ("weird.", ""));
    }

    #[test]
    fn empty_filters_match_everything() {
        assert!(Filters::default().matches(&file("x", 0, 0), now()));
    }

    #[test]
    fn extensions_filter() {
        let f = Filters {
            extensions: vec!["pdf".into(), "tar.gz".into()],
            ..Default::default()
        };
        assert!(f.matches(&file("a.pdf", 1, 0), now()));
        assert!(f.matches(&file("A.PDF", 1, 0), now()));
        assert!(f.matches(&file("backup.tar.gz", 1, 0), now()));
        assert!(!f.matches(&file("a.gz", 1, 0), now()));
        assert!(!f.matches(&file("pdf", 1, 0), now()));
        assert!(!f.matches(&file(".pdf", 1, 0), now()));
        assert!(!f.matches(&file("a.pdfx", 1, 0), now()));
    }

    #[test]
    fn glob_filter() {
        let f = Filters {
            name_glob: Some(glob("*invoice*")),
            ..Default::default()
        };
        assert!(f.matches(&file("May-Invoice-12.pdf", 1, 0), now()));
        assert!(!f.matches(&file("receipt.pdf", 1, 0), now()));
    }

    #[test]
    fn regex_filter() {
        let f = Filters {
            name_regex: Some(Regex::new(r"(?i)^(screenshot|ekran görüntüsü)").unwrap()),
            ..Default::default()
        };
        assert!(f.matches(&file("Screenshot 2026-01-01.png", 1, 0), now()));
        assert!(f.matches(&file("Ekran görüntüsü 1.png", 1, 0), now()));
        assert!(!f.matches(&file("my screenshot.png", 1, 0), now()));
    }

    #[test]
    fn size_filters() {
        let f = Filters {
            size_min: Some(100),
            size_max: Some(200),
            ..Default::default()
        };
        assert!(!f.matches(&file("a", 99, 0), now()));
        assert!(f.matches(&file("a", 100, 0), now()));
        assert!(f.matches(&file("a", 200, 0), now()));
        assert!(!f.matches(&file("a", 201, 0), now()));
    }

    #[test]
    fn age_filters_modified() {
        let older = Filters {
            older_than: Some(DAY * 30),
            ..Default::default()
        };
        assert!(older.matches(&file("a", 1, 31), now()));
        assert!(older.matches(&file("a", 1, 30), now()));
        assert!(!older.matches(&file("a", 1, 29), now()));

        let newer = Filters {
            newer_than: Some(DAY * 7),
            ..Default::default()
        };
        assert!(newer.matches(&file("a", 1, 6), now()));
        assert!(!newer.matches(&file("a", 1, 7), now()));

        // Future dates count as new.
        let mut future = file("a", 1, 0);
        future.modified = Some(now() + DAY);
        assert!(newer.matches(&future, now()));
        assert!(!older.matches(&future, now()));
    }

    #[test]
    fn age_filter_created_and_missing_dates() {
        let f = Filters {
            older_than: Some(DAY),
            date_field: DateField::Created,
            ..Default::default()
        };
        let mut a = file("a", 1, 0);
        a.created = Some(now() - DAY * 5);
        assert!(f.matches(&a, now()));
        a.created = None;
        assert!(!f.matches(&a, now()), "unknown creation date never matches");
    }

    #[test]
    fn kinds_filter() {
        let f = Filters {
            kinds: vec![FileKind::Installers, FileKind::Archives],
            ..Default::default()
        };
        assert!(f.matches(&file("setup.EXE", 1, 0), now()));
        assert!(f.matches(&file("x.zip", 1, 0), now()));
        assert!(!f.matches(&file("x.png", 1, 0), now()));
        assert!(!f.matches(&file("noext", 1, 0), now()));
    }

    #[test]
    fn all_filters_are_combined_with_and() {
        let f = Filters {
            kinds: vec![FileKind::Documents],
            name_glob: Some(glob("*fatura*")),
            size_max: Some(1000),
            ..Default::default()
        };
        assert!(f.matches(&file("fatura.pdf", 10, 0), now()));
        assert!(!f.matches(&file("fatura.png", 10, 0), now()));
        assert!(!f.matches(&file("fatura.pdf", 5000, 0), now()));
        assert!(!f.matches(&file("rapor.pdf", 10, 0), now()));
    }
}
