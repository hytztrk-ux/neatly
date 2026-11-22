//! # neatly-core
//!
//! The library behind [neatly](https://github.com/hytztrk-ux/neatly), a safe, rule-based file
//! organizer. Everything the CLI and GUI do lives here:
//!
//! * [`config`]: the TOML rule file and its validation,
//! * [`filter`]: matching files against a rule's filters,
//! * [`plan`]: building a side-effect free plan,
//! * [`exec`]: executing a plan while writing an undo [`journal`],
//! * [`undo`]: reversing the last run,
//! * [`watch`]: organizing new files as they arrive.
//!
//! The usual entry point is [`Engine`]:
//!
//! ```no_run
//! use neatly_core::{Engine, EngineOptions};
//! # fn main() -> Result<(), neatly_core::Error> {
//! let engine = Engine::from_file("neatly.toml".as_ref(), EngineOptions::default())?;
//! let plan = engine.plan();              // look first ...
//! for a in &plan.actions {
//!     println!("{} {}", a.action, a.source.display());
//! }
//! let report = engine.run(&plan);        // ... then act
//! println!("{} done, {} failed", report.done(), report.failed());
//! engine.undo()?;                        // and change your mind
//! # Ok(()) }
//! ```

pub mod config;
pub mod engine;
pub mod error;
pub mod exec;
pub mod expand;
pub mod filter;
pub mod journal;
pub mod kind;
pub mod paths;
pub mod plan;
pub mod template;
pub mod trash;
pub mod undo;
pub mod units;
pub mod watch;

pub use config::{
    ActionKind, CompiledConfig, Config, ConflictPolicy, EXAMPLE_CONFIG, RuleConfig, Settings,
    default_config_path, default_journal_dir,
};
pub use engine::{Engine, EngineOptions};
pub use error::{Error, Result, ValidationIssue};
pub use exec::{Outcome, RunReport};
pub use expand::{Environment, SystemEnvironment};
pub use filter::DateField;
pub use kind::FileKind;
pub use plan::{Plan, PlanNote, PlannedAction};
pub use trash::{FolderTrash, SystemTrash, TrashBackend};
pub use undo::UndoReport;
pub use watch::{WatchEvent, WatchOptions};
