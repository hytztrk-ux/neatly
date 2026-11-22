//! Executing a [`Plan`], recording every change in the undo journal.

use std::fs::{self, OpenOptions};
use std::io;
use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::config::{ActionKind, ConflictPolicy};
use crate::error::Result;
use crate::journal::{Journal, JournalEntry};
use crate::paths::{exists_no_follow, numbered_alternative};
use crate::plan::{Plan, PlannedAction};
use crate::trash::TrashBackend;

/// What happened to one planned action.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum Outcome {
    /// The action was carried out. `destination` is the final path (move/copy/rename).
    Done {
        #[serde(skip_serializing_if = "Option::is_none")]
        destination: Option<PathBuf>,
        /// The existing destination was sent to the trash first.
        replaced_existing: bool,
    },
    /// Nothing was done, on purpose.
    Skipped { reason: String },
    /// The action failed; nothing was changed for this file.
    Failed { error: String },
}

/// A planned action together with its outcome.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ActionResult {
    /// The planned action.
    #[serde(flatten)]
    pub action: PlannedAction,
    /// What happened.
    pub outcome: Outcome,
}

/// Result of executing a plan.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct RunReport {
    /// The journal written for this run (None if nothing changed).
    pub journal: Option<PathBuf>,
    /// One entry per planned action, in plan order.
    pub results: Vec<ActionResult>,
}

impl RunReport {
    fn count(&self, f: impl Fn(&Outcome) -> bool) -> usize {
        self.results.iter().filter(|r| f(&r.outcome)).count()
    }
    /// Number of actions carried out (excluding `skip`).
    pub fn done(&self) -> usize {
        self.results
            .iter()
            .filter(|r| {
                matches!(r.outcome, Outcome::Done { .. }) && r.action.action != ActionKind::Skip
            })
            .count()
    }
    /// Number of skipped actions.
    pub fn skipped(&self) -> usize {
        self.count(|o| matches!(o, Outcome::Skipped { .. }))
    }
    /// Number of failed actions.
    pub fn failed(&self) -> usize {
        self.count(|o| matches!(o, Outcome::Failed { .. }))
    }
}

/// Moves a file, falling back to copy + delete across file systems. Never follows
/// or replaces anything on purpose: callers check the destination first.
pub fn move_file(from: &Path, to: &Path) -> io::Result<()> {
    match fs::rename(from, to) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == io::ErrorKind::CrossesDevices => {
            copy_file(from, to)?;
            fs::remove_file(from)
        }
        Err(e) => Err(e),
    }
}

/// Copies a file and keeps its modification time.
pub fn copy_file(from: &Path, to: &Path) -> io::Result<()> {
    fs::copy(from, to)?;
    if let Ok(mtime) = fs::metadata(from).and_then(|m| m.modified())
        && let Ok(f) = OpenOptions::new().write(true).open(to)
    {
        let _ = f.set_modified(mtime);
    }
    Ok(())
}

/// Creates `dir` and any missing parents, journaling each folder created.
fn ensure_dir(dir: &Path, journal: &mut Journal) -> Result<std::result::Result<(), String>> {
    let mut missing = Vec::new();
    let mut cur = Some(dir);
    while let Some(d) = cur {
        if d.as_os_str().is_empty() || d.is_dir() {
            break;
        }
        missing.push(d.to_path_buf());
        cur = d.parent();
    }
    for d in missing.iter().rev() {
        match fs::create_dir(d) {
            Ok(()) => journal.record(JournalEntry::CreatedDir { path: d.clone() })?,
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists && d.is_dir() => {}
            Err(e) => return Ok(Err(format!("cannot create folder {}: {e}", d.display()))),
        }
    }
    Ok(Ok(()))
}

/// Executes `plan`. Each change is journaled right after it happens. If the journal
/// cannot be written, execution stops (remaining actions are reported as failed), so
/// that nothing is changed without a way back.
pub fn execute(
    plan: &Plan,
    trash: &dyn TrashBackend,
    journal: &mut Journal,
    protected: &[PathBuf],
) -> RunReport {
    let mut results = Vec::with_capacity(plan.actions.len());
    let mut aborted: Option<String> = None;
    for action in &plan.actions {
        let outcome = if let Some(reason) = &aborted {
            Outcome::Failed {
                error: format!("not attempted: {reason}"),
            }
        } else {
            match execute_one(action, trash, journal, protected) {
                Ok(o) => o,
                Err(e) => {
                    let msg = format!("journal could not be written ({e})");
                    aborted = Some(msg.clone());
                    Outcome::Failed { error: msg }
                }
            }
        };
        results.push(ActionResult {
            action: action.clone(),
            outcome,
        });
    }
    RunReport {
        journal: journal.path().map(Path::to_path_buf),
        results,
    }
}

fn failed(error: impl Into<String>) -> Outcome {
    Outcome::Failed {
        error: error.into(),
    }
}

fn execute_one(
    a: &PlannedAction,
    trash: &dyn TrashBackend,
    journal: &mut Journal,
    protected: &[PathBuf],
) -> Result<Outcome> {
    if a.action == ActionKind::Skip {
        return Ok(Outcome::Done {
            destination: None,
            replaced_existing: false,
        });
    }
    let is_protected = |p: &Path| protected.iter().any(|x| p == x || p.starts_with(x));
    // The file must still be a regular file (not replaced by a symlink meanwhile).
    match fs::symlink_metadata(&a.source) {
        Ok(m) if m.file_type().is_file() => {}
        Ok(_) => return Ok(failed("source is no longer a regular file")),
        Err(e) => return Ok(failed(format!("source is gone: {e}"))),
    }
    if is_protected(&a.source) {
        return Ok(failed("refusing to touch a protected neatly file"));
    }
    let rule = a.rule.clone();
    match a.action {
        ActionKind::Trash => {
            if let Err(e) = trash.trash(&a.source) {
                return Ok(failed(format!("cannot move to {}: {e}", trash.describe())));
            }
            journal.record(JournalEntry::Trashed {
                rule,
                path: a.source.clone(),
            })?;
            Ok(Outcome::Done {
                destination: None,
                replaced_existing: false,
            })
        }
        ActionKind::Delete => {
            if let Err(e) = fs::remove_file(&a.source) {
                return Ok(failed(format!("cannot delete: {e}")));
            }
            journal.record(JournalEntry::Deleted {
                rule,
                path: a.source.clone(),
            })?;
            Ok(Outcome::Done {
                destination: None,
                replaced_existing: false,
            })
        }
        ActionKind::Move | ActionKind::Copy | ActionKind::Rename => {
            let Some(planned) = a.destination.clone() else {
                return Ok(failed("no destination in plan"));
            };
            // Re-check conflicts: the disk may have changed since planning.
            let same = same_file::is_same_file(&a.source, &planned).unwrap_or(false);
            let mut dest = planned.clone();
            let mut replace = false;
            if !same && exists_no_follow(&planned) {
                let existing_is_file = fs::symlink_metadata(&planned)
                    .map(|m| m.file_type().is_file())
                    .unwrap_or(false);
                match a.on_conflict {
                    ConflictPolicy::Skip => {
                        return Ok(Outcome::Skipped {
                            reason: format!("{} already exists", planned.display()),
                        });
                    }
                    ConflictPolicy::Overwrite if existing_is_file => replace = true,
                    _ => {
                        dest = match numbered_alternative(&planned, |p| !exists_no_follow(p)) {
                            Some(p) => p,
                            None => return Ok(failed("no free numbered name found")),
                        };
                    }
                }
            }
            if is_protected(&dest) {
                return Ok(failed("refusing to overwrite a protected neatly file"));
            }
            if let Some(parent) = dest.parent()
                && let Err(msg) = ensure_dir(parent, journal)?
            {
                return Ok(failed(msg));
            }
            if replace {
                if let Err(e) = trash.trash(&dest) {
                    return Ok(failed(format!(
                        "cannot move the existing {} to {}: {e}",
                        dest.display(),
                        trash.describe()
                    )));
                }
                journal.record(JournalEntry::ReplacedExisting {
                    rule: rule.clone(),
                    path: dest.clone(),
                })?;
            }
            let res = match a.action {
                ActionKind::Copy => copy_file(&a.source, &dest),
                _ => move_file(&a.source, &dest),
            };
            if let Err(e) = res {
                return Ok(failed(format!(
                    "cannot {} to {}: {e}",
                    a.action,
                    dest.display()
                )));
            }
            let entry = match a.action {
                ActionKind::Copy => JournalEntry::Copied {
                    rule,
                    from: a.source.clone(),
                    to: dest.clone(),
                },
                ActionKind::Rename => JournalEntry::Renamed {
                    rule,
                    from: a.source.clone(),
                    to: dest.clone(),
                },
                _ => JournalEntry::Moved {
                    rule,
                    from: a.source.clone(),
                    to: dest.clone(),
                },
            };
            journal.record(entry)?;
            Ok(Outcome::Done {
                destination: Some(dest),
                replaced_existing: replace,
            })
        }
        ActionKind::Skip => unreachable!("handled above"),
    }
}
