//! Reversing the last run from its journal.

use std::fs;
use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::error::{Error, Result};
use crate::exec::move_file;
use crate::journal::{JournalEntry, latest_journal, mark_undone, read_journal};
use crate::paths::exists_no_follow;

/// A file that was put back.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Restored {
    /// Where the file was after the run.
    pub from: PathBuf,
    /// Where it is again now.
    pub to: PathBuf,
}

/// Something neatly cannot bring back by itself.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct NotRestorable {
    /// The affected path.
    pub path: PathBuf,
    /// Why, and what the user can do.
    pub reason: String,
}

/// Result of an undo.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Default)]
pub struct UndoReport {
    /// The journal that was undone (now renamed to `*.undone.jsonl`).
    pub journal: PathBuf,
    /// Files moved back.
    pub restored: Vec<Restored>,
    /// Copies made by the run that were removed again.
    pub removed_copies: Vec<PathBuf>,
    /// Trashed, deleted or replaced files.
    pub not_restorable: Vec<NotRestorable>,
    /// Operations that could not be reversed.
    pub failed: Vec<NotRestorable>,
    /// Empty folders created by the run that were removed.
    pub removed_dirs: Vec<PathBuf>,
}

/// Undoes the most recent run recorded in `journal_dir`.
pub fn undo_last(journal_dir: &Path) -> Result<UndoReport> {
    let path = latest_journal(journal_dir)?
        .ok_or_else(|| Error::NothingToUndo(journal_dir.to_path_buf()))?;
    let entries = read_journal(&path)?;
    let mut report = UndoReport::default();

    for entry in entries.into_iter().rev() {
        match entry {
            JournalEntry::Header { .. } => {}
            JournalEntry::Moved { from, to, .. } | JournalEntry::Renamed { from, to, .. } => {
                if !exists_no_follow(&to) {
                    report.failed.push(NotRestorable {
                        path: to,
                        reason: "the file is no longer where neatly put it".into(),
                    });
                    continue;
                }
                if exists_no_follow(&from) {
                    report.failed.push(NotRestorable {
                        path: to,
                        reason: format!("{} is occupied by another file now", from.display()),
                    });
                    continue;
                }
                if let Some(parent) = from.parent()
                    && let Err(e) = fs::create_dir_all(parent) {
                        report.failed.push(NotRestorable {
                            path: to,
                            reason: format!("cannot recreate {}: {e}", parent.display()),
                        });
                        continue;
                    }
                match move_file(&to, &from) {
                    Ok(()) => report.restored.push(Restored { from: to, to: from }),
                    Err(e) => report.failed.push(NotRestorable {
                        path: to,
                        reason: format!("cannot move back: {e}"),
                    }),
                }
            }
            JournalEntry::Copied { from, to, .. } => {
                let same_len = match (fs::metadata(&from), fs::metadata(&to)) {
                    (Ok(a), Ok(b)) => a.len() == b.len(),
                    _ => false,
                };
                if !exists_no_follow(&to) {
                    continue; // copy already gone, nothing to do
                }
                if !same_len {
                    report.failed.push(NotRestorable {
                        path: to,
                        reason: "the copy was kept because the original is missing or differs".into(),
                    });
                    continue;
                }
                match fs::remove_file(&to) {
                    Ok(()) => report.removed_copies.push(to),
                    Err(e) => report.failed.push(NotRestorable {
                        path: to,
                        reason: format!("cannot remove copy: {e}"),
                    }),
                }
            }
            JournalEntry::Trashed { path, .. } => report.not_restorable.push(NotRestorable {
                path,
                reason: "was moved to the trash; restore it from your recycle bin".into(),
            }),
            JournalEntry::ReplacedExisting { path, .. } => report.not_restorable.push(NotRestorable {
                path,
                reason: "the file that was overwritten is in the trash; restore it from your recycle bin".into(),
            }),
            JournalEntry::Deleted { path, .. } => report.not_restorable.push(NotRestorable {
                path,
                reason: "was deleted permanently (allow_delete = true)".into(),
            }),
            JournalEntry::CreatedDir { path } => {
                if fs::remove_dir(&path).is_ok() {
                    report.removed_dirs.push(path);
                }
            }
        }
    }
    report.journal = mark_undone(&path)?;
    Ok(report)
}
