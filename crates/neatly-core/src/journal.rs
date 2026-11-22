//! The undo journal: one JSON-lines file per run, written while the run executes.

use std::fs::{File, OpenOptions};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};

/// Journal format version.
pub const JOURNAL_FORMAT: u32 = 1;

const PREFIX: &str = "run-";
const SUFFIX: &str = ".jsonl";
const UNDONE_SUFFIX: &str = ".undone.jsonl";

/// One line of the journal.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum JournalEntry {
    /// First line of every journal.
    Header {
        format: u32,
        neatly_version: String,
        started_at: String,
    },
    /// A folder neatly had to create.
    CreatedDir { path: PathBuf },
    /// A file was moved.
    Moved {
        rule: String,
        from: PathBuf,
        to: PathBuf,
    },
    /// A file was renamed in place.
    Renamed {
        rule: String,
        from: PathBuf,
        to: PathBuf,
    },
    /// A file was copied.
    Copied {
        rule: String,
        from: PathBuf,
        to: PathBuf,
    },
    /// A file was sent to the trash.
    Trashed { rule: String, path: PathBuf },
    /// A file was deleted permanently.
    Deleted { rule: String, path: PathBuf },
    /// An existing destination file was sent to the trash to make room (overwrite).
    ReplacedExisting { rule: String, path: PathBuf },
}

/// Writer for the journal of one run. The file is only created once the first entry
/// is recorded, so runs that change nothing leave no journal behind.
#[derive(Debug)]
pub struct Journal {
    dir: PathBuf,
    path: Option<PathBuf>,
    file: Option<File>,
}

impl Journal {
    /// Prepares a journal in `dir` (created on first write).
    pub fn new(dir: impl Into<PathBuf>) -> Self {
        Journal {
            dir: dir.into(),
            path: None,
            file: None,
        }
    }

    /// Path of the journal file, once it exists.
    pub fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }

    fn open(&mut self) -> Result<&mut File> {
        if self.file.is_none() {
            std::fs::create_dir_all(&self.dir).map_err(|source| Error::Journal {
                path: self.dir.clone(),
                source,
            })?;
            let stamp = chrono::Utc::now().format("%Y%m%d-%H%M%S%.3f").to_string();
            let mut n = 0u32;
            let (path, file) = loop {
                let name = if n == 0 {
                    format!("{PREFIX}{stamp}{SUFFIX}")
                } else {
                    format!("{PREFIX}{stamp}-{n:03}{SUFFIX}")
                };
                let path = self.dir.join(name);
                match OpenOptions::new().write(true).create_new(true).open(&path) {
                    Ok(f) => break (path, f),
                    Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists && n < 999 => n += 1,
                    Err(source) => return Err(Error::Journal { path, source }),
                }
            };
            self.path = Some(path);
            self.file = Some(file);
            let header = JournalEntry::Header {
                format: JOURNAL_FORMAT,
                neatly_version: env!("CARGO_PKG_VERSION").to_owned(),
                started_at: chrono::Local::now().to_rfc3339(),
            };
            self.write_line(&header)?;
        }
        Ok(self.file.as_mut().expect("journal file is open"))
    }

    fn write_line(&mut self, entry: &JournalEntry) -> Result<()> {
        let path = self.path.clone().unwrap_or_else(|| self.dir.clone());
        let mut line = serde_json::to_string(entry).map_err(|e| Error::Journal {
            path: path.clone(),
            source: std::io::Error::other(e),
        })?;
        line.push('\n');
        let file = self.file.as_mut().expect("journal file is open");
        file.write_all(line.as_bytes())
            .and_then(|_| file.flush())
            .map_err(|source| Error::Journal { path, source })
    }

    /// Appends an entry (and flushes it to the OS) before returning.
    pub fn record(&mut self, entry: JournalEntry) -> Result<()> {
        self.open()?;
        self.write_line(&entry)
    }
}

/// Finds the most recent journal that has not been undone yet.
pub fn latest_journal(dir: &Path) -> Result<Option<PathBuf>> {
    let read = match std::fs::read_dir(dir) {
        Ok(r) => r,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(source) => {
            return Err(Error::Journal {
                path: dir.to_path_buf(),
                source,
            });
        }
    };
    let mut best: Option<(String, PathBuf)> = None;
    for entry in read.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with(PREFIX) && name.ends_with(SUFFIX) && !name.ends_with(UNDONE_SUFFIX) {
            let key = name.clone();
            if best.as_ref().is_none_or(|(b, _)| key > *b) {
                best = Some((key, entry.path()));
            }
        }
    }
    Ok(best.map(|(_, p)| p))
}

/// Reads all entries of a journal. A truncated last line (e.g. after a crash) is ignored.
pub fn read_journal(path: &Path) -> Result<Vec<JournalEntry>> {
    let file = File::open(path).map_err(|source| Error::Journal {
        path: path.to_path_buf(),
        source,
    })?;
    let lines: Vec<String> = BufReader::new(file)
        .lines()
        .collect::<std::io::Result<_>>()
        .map_err(|source| Error::Journal {
            path: path.to_path_buf(),
            source,
        })?;
    let mut entries = Vec::new();
    let count = lines.len();
    for (i, line) in lines.iter().enumerate() {
        if line.trim().is_empty() {
            continue;
        }
        match serde_json::from_str::<JournalEntry>(line) {
            Ok(e) => entries.push(e),
            Err(_) if i + 1 == count => {} // torn final write
            Err(e) => {
                return Err(Error::JournalCorrupt {
                    path: path.to_path_buf(),
                    message: format!("line {}: {e}", i + 1),
                });
            }
        }
    }
    match entries.first() {
        Some(JournalEntry::Header { format, .. }) if *format <= JOURNAL_FORMAT => Ok(entries),
        Some(JournalEntry::Header { format, .. }) => Err(Error::JournalCorrupt {
            path: path.to_path_buf(),
            message: format!("written by a newer neatly (format {format})"),
        }),
        _ => Err(Error::JournalCorrupt {
            path: path.to_path_buf(),
            message: "missing header".into(),
        }),
    }
}

/// Marks a journal as undone by renaming `run-X.jsonl` to `run-X.undone.jsonl`.
pub fn mark_undone(path: &Path) -> Result<PathBuf> {
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let base = name.strip_suffix(SUFFIX).unwrap_or(&name);
    let target = path.with_file_name(format!("{base}{UNDONE_SUFFIX}"));
    std::fs::rename(path, &target).map_err(|source| Error::Journal {
        path: path.to_path_buf(),
        source,
    })?;
    Ok(target)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lazily_created_and_readable() {
        let dir = tempfile::tempdir().unwrap();
        let jdir = dir.path().join("journal");
        let mut j = Journal::new(&jdir);
        assert!(j.path().is_none());
        assert!(latest_journal(&jdir).unwrap().is_none());
        j.record(JournalEntry::Trashed {
            rule: "r".into(),
            path: "/x".into(),
        })
        .unwrap();
        let p = j.path().unwrap().to_path_buf();
        assert_eq!(latest_journal(&jdir).unwrap(), Some(p.clone()));
        let entries = read_journal(&p).unwrap();
        assert_eq!(entries.len(), 2);
        assert!(matches!(entries[0], JournalEntry::Header { .. }));

        let undone = mark_undone(&p).unwrap();
        assert!(undone.to_string_lossy().ends_with(".undone.jsonl"));
        assert!(latest_journal(&jdir).unwrap().is_none());
    }

    #[test]
    fn torn_last_line_is_tolerated_but_corruption_is_not() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("run-1.jsonl");
        let header = r#"{"op":"header","format":1,"neatly_version":"0","started_at":"x"}"#;
        std::fs::write(&p, format!("{header}\n{{\"op\":\"mov")).unwrap();
        assert_eq!(read_journal(&p).unwrap().len(), 1);
        std::fs::write(&p, format!("{header}\ngarbage\n{header}\n")).unwrap();
        assert!(matches!(
            read_journal(&p),
            Err(Error::JournalCorrupt { .. })
        ));
    }
}
