//! [`Engine`]: the high level entry point used by the CLI and the GUI.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::SystemTime;

use crate::config::{CompileOptions, CompiledConfig, Config, default_journal_dir};
use crate::error::{Error, Result};
use crate::exec::{RunReport, execute};
use crate::expand::{Environment, SystemEnvironment, expand_path};
use crate::journal::Journal;
use crate::paths::canonicalize_lossy;
use crate::plan::{Plan, Planner};
use crate::trash::{SystemTrash, TrashBackend};
use crate::undo::{UndoReport, undo_last};

/// Options for building an [`Engine`].
#[derive(Clone)]
pub struct EngineOptions {
    /// The config file the rules came from; it is protected from every rule.
    pub config_path: Option<PathBuf>,
    /// Overrides the journal folder from the config / platform default.
    pub journal_dir: Option<PathBuf>,
    /// Allow a filesystem root or the home folder itself as a source.
    pub force: bool,
    /// Home directory and environment variables.
    pub env: Arc<dyn Environment>,
    /// Where trashed files go.
    pub trash: Arc<dyn TrashBackend>,
}

impl Default for EngineOptions {
    fn default() -> Self {
        EngineOptions {
            config_path: None,
            journal_dir: None,
            force: false,
            env: Arc::new(SystemEnvironment),
            trash: Arc::new(SystemTrash),
        }
    }
}

/// A validated configuration plus everything needed to plan, run and undo.
pub struct Engine {
    compiled: CompiledConfig,
    journal_dir: PathBuf,
    protected: Vec<PathBuf>,
    trash: Arc<dyn TrashBackend>,
    env: Arc<dyn Environment>,
}

impl Engine {
    /// Validates `config` and prepares an engine.
    pub fn new(config: &Config, opts: EngineOptions) -> Result<Engine> {
        let compiled = config.compile(&CompileOptions {
            env: opts.env.as_ref(),
            force: opts.force,
        })?;
        let journal_dir = match (&opts.journal_dir, &config.settings.journal_dir) {
            (Some(dir), _) => dir.clone(),
            (None, Some(configured)) => {
                expand_path(configured, opts.env.as_ref()).map_err(|reason| {
                    Error::PathExpansion {
                        input: configured.clone(),
                        reason,
                    }
                })?
            }
            (None, None) => {
                default_journal_dir().ok_or(Error::NoPlatformDir("the local data folder"))?
            }
        };
        let journal_dir = canonicalize_lossy(&journal_dir);
        let mut protected = vec![journal_dir.clone()];
        if let Some(cfg) = &opts.config_path {
            let c = canonicalize_lossy(cfg);
            // Also protect the temporary file used while saving.
            protected.push(c.with_extension("toml.tmp"));
            protected.push(c);
        }
        Ok(Engine {
            compiled,
            journal_dir,
            protected,
            trash: opts.trash,
            env: opts.env,
        })
    }

    /// Loads the config file at `path` and prepares an engine (the file is protected).
    pub fn from_file(path: &Path, mut opts: EngineOptions) -> Result<Engine> {
        let config = Config::load(path)?;
        opts.config_path = Some(path.to_path_buf());
        Engine::new(&config, opts)
    }

    /// The validated configuration (including warnings).
    pub fn compiled(&self) -> &CompiledConfig {
        &self.compiled
    }

    /// Where undo journals are written.
    pub fn journal_dir(&self) -> &Path {
        &self.journal_dir
    }

    /// Paths no rule may ever touch (journal folder, config file).
    pub fn protected_paths(&self) -> &[PathBuf] {
        &self.protected
    }

    /// The user's home directory, for display purposes.
    pub fn home_dir(&self) -> Option<PathBuf> {
        self.env
            .home_dir()
            .map(|h| dunce::canonicalize(&h).unwrap_or(h))
    }

    /// Builds a plan for all source folders. Changes nothing.
    pub fn plan(&self) -> Plan {
        self.plan_at(SystemTime::now())
    }

    /// Like [`Engine::plan`], evaluating age filters as if it was `now`.
    pub fn plan_at(&self, now: SystemTime) -> Plan {
        let mut plan = Planner::new(&self.compiled, &self.protected, now).plan_all();
        for w in &self.compiled.warnings {
            if w.field != "sources" {
                plan.warnings.insert(0, w.to_string());
            }
        }
        plan
    }

    /// Builds a plan for specific files only (used by the watcher).
    pub fn plan_paths(&self, paths: &[PathBuf]) -> Plan {
        Planner::new(&self.compiled, &self.protected, SystemTime::now()).plan_paths(paths)
    }

    /// Executes a plan, writing an undo journal.
    pub fn run(&self, plan: &Plan) -> RunReport {
        let mut journal = Journal::new(&self.journal_dir);
        execute(plan, self.trash.as_ref(), &mut journal, &self.protected)
    }

    /// Reverses the most recent run.
    pub fn undo(&self) -> Result<UndoReport> {
        undo_last(&self.journal_dir)
    }
}
