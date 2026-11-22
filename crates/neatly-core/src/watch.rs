//! Watching source folders and organizing new files once they have settled.

use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::time::{Duration, Instant, SystemTime};

use notify::{EventKind, RecursiveMode, Watcher};

use crate::engine::Engine;
use crate::error::{Error, Result};
use crate::exec::{Outcome, RunReport};
use crate::plan::Plan;

/// Something the watcher wants to tell its caller.
#[derive(Debug)]
pub enum WatchEvent {
    /// Watching has started on these folders.
    Started {
        /// `(folder, recursive)`.
        folders: Vec<(PathBuf, bool)>,
    },
    /// Settled files were organized.
    Ran {
        /// The plan for the settled files.
        plan: Plan,
        /// What happened.
        report: RunReport,
    },
    /// A non-fatal problem.
    Warning(String),
}

/// Watcher tuning.
#[derive(Debug, Clone)]
pub struct WatchOptions {
    /// How long a file must stay unchanged before it is handled.
    pub settle: Duration,
    /// How often pending files are checked.
    pub tick: Duration,
}

impl Default for WatchOptions {
    fn default() -> Self {
        WatchOptions {
            settle: Duration::from_secs(crate::config::DEFAULT_SETTLE_SECONDS),
            tick: Duration::from_millis(200),
        }
    }
}

type Signature = (u64, Option<SystemTime>);

const STARTUP_REPLAY_GRACE: Duration = Duration::from_secs(3);

struct Pending {
    last_change: Instant,
    signature: Option<Signature>,
}

fn signature(path: &std::path::Path) -> Option<Signature> {
    let m = std::fs::symlink_metadata(path).ok()?;
    if !m.file_type().is_file() {
        return None;
    }
    Some((m.len(), m.modified().ok()))
}

impl Engine {
    /// Watches every existing source folder until `stop` becomes true, organizing files
    /// that appear or change once they have been quiet for `opts.settle`.
    ///
    /// Files neatly itself just produced are ignored for a while, so rename rules cannot
    /// loop. Existing files are not touched when watching starts; use [`Engine::plan`]
    /// and [`Engine::run`] for that.
    pub fn watch(
        &self,
        opts: &WatchOptions,
        stop: &AtomicBool,
        on_event: &mut dyn FnMut(WatchEvent),
    ) -> Result<()> {
        let mut folders: BTreeMap<PathBuf, bool> = BTreeMap::new();
        for rule in &self.compiled().rules {
            for src in &rule.sources {
                if let Ok(p) = dunce::canonicalize(&src.path)
                    && p.is_dir()
                {
                    *folders.entry(p).or_insert(false) |= rule.recursive;
                }
            }
        }
        if folders.is_empty() {
            return Err(Error::NothingToWatch);
        }

        // FSEvents on macOS replays events for files written shortly before the stream
        // was opened. During a short grace period, events for files last modified before
        // we started are dropped, so files that were already there stay where they are.
        let started_at = SystemTime::now();
        let replay_until = Instant::now() + STARTUP_REPLAY_GRACE;

        let (tx, rx) = mpsc::channel();
        let mut watcher = notify::recommended_watcher(move |res| {
            let _ = tx.send(res);
        })?;
        for (dir, recursive) in &folders {
            let mode = if *recursive {
                RecursiveMode::Recursive
            } else {
                RecursiveMode::NonRecursive
            };
            watcher.watch(dir, mode)?;
        }
        on_event(WatchEvent::Started {
            folders: folders.into_iter().collect(),
        });

        let mut pending: HashMap<PathBuf, Pending> = HashMap::new();
        let mut own_outputs: HashMap<PathBuf, Instant> = HashMap::new();
        let ignore_own_for = (opts.settle * 3).max(Duration::from_secs(5));

        while !stop.load(Ordering::Relaxed) {
            let mut handle =
                |res: notify::Result<notify::Event>, pending: &mut HashMap<PathBuf, Pending>| {
                    match res {
                        Ok(event) => {
                            if matches!(
                                event.kind,
                                EventKind::Create(_)
                                    | EventKind::Modify(_)
                                    | EventKind::Any
                                    | EventKind::Other
                            ) {
                                for p in event.paths {
                                    let sig = signature(&p);
                                    let Some((_, modified)) = sig else {
                                        continue;
                                    };
                                    if Instant::now() < replay_until
                                        && modified.is_some_and(|m| m < started_at)
                                    {
                                        continue;
                                    }
                                    pending.insert(
                                        p,
                                        Pending {
                                            last_change: Instant::now(),
                                            signature: sig,
                                        },
                                    );
                                }
                            }
                        }
                        Err(e) => on_event(WatchEvent::Warning(format!("watch error: {e}"))),
                    }
                };
            match rx.recv_timeout(opts.tick) {
                Ok(res) => {
                    handle(res, &mut pending);
                    while let Ok(res) = rx.try_recv() {
                        handle(res, &mut pending);
                    }
                }
                Err(mpsc::RecvTimeoutError::Timeout) => {}
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
            }

            let now = Instant::now();
            own_outputs.retain(|_, t| now.duration_since(*t) < ignore_own_for);
            let mut ready = Vec::new();
            pending.retain(|path, st| {
                if now.duration_since(st.last_change) < opts.settle {
                    return true;
                }
                let sig = signature(path);
                if sig.is_none() {
                    return false; // gone or not a regular file
                }
                if sig != st.signature {
                    st.signature = sig;
                    st.last_change = now;
                    return true; // still being written
                }
                if !own_outputs.contains_key(path) {
                    ready.push(path.clone());
                }
                false
            });
            if ready.is_empty() {
                continue;
            }
            ready.sort();
            let plan = self.plan_paths(&ready);
            for w in &plan.warnings {
                on_event(WatchEvent::Warning(w.clone()));
            }
            if plan.is_empty() {
                continue;
            }
            let report = self.run(&plan);
            for r in &report.results {
                if let Outcome::Done {
                    destination: Some(d),
                    ..
                } = &r.outcome
                {
                    own_outputs.insert(d.clone(), Instant::now());
                }
            }
            on_event(WatchEvent::Ran { plan, report });
        }
        Ok(())
    }
}
