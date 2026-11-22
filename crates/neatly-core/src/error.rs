//! Error types used throughout neatly.

use std::fmt;
use std::path::PathBuf;

/// Convenient result alias.
pub type Result<T, E = Error> = std::result::Result<T, E>;

/// A single problem found while validating a configuration.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct ValidationIssue {
    /// Name (or 1-based index) of the rule the issue belongs to, if any.
    pub rule: Option<String>,
    /// Config field the issue is about, e.g. `older_than`.
    pub field: String,
    /// Human readable description.
    pub message: String,
}

impl ValidationIssue {
    pub(crate) fn new(rule: Option<&str>, field: &str, message: impl Into<String>) -> Self {
        Self {
            rule: rule.map(str::to_owned),
            field: field.to_owned(),
            message: message.into(),
        }
    }
}

impl fmt::Display for ValidationIssue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.rule {
            Some(rule) => write!(f, "rule \"{}\", `{}`: {}", rule, self.field, self.message),
            None => write!(f, "`{}`: {}", self.field, self.message),
        }
    }
}

fn join_issues(issues: &[ValidationIssue]) -> String {
    issues
        .iter()
        .map(|i| format!("  - {i}"))
        .collect::<Vec<_>>()
        .join("\n")
}

/// Every error neatly can report.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// The configuration file could not be read.
    #[error("cannot read config file {path}: {source}")]
    ConfigRead {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },

    /// The configuration file is not valid TOML or has unknown/mistyped keys.
    #[error("cannot parse config file {path}:\n{message}")]
    ConfigParse { path: PathBuf, message: String },

    /// The configuration could not be serialized (should not normally happen).
    #[error("cannot serialize config: {0}")]
    ConfigSerialize(String),

    /// The configuration parsed, but its contents are invalid.
    #[error("invalid configuration ({} problem(s)):\n{}", .0.len(), join_issues(.0))]
    Invalid(Vec<ValidationIssue>),

    /// A duration such as `30d` could not be parsed.
    #[error("invalid duration {input:?}: {reason}")]
    InvalidDuration { input: String, reason: String },

    /// A size such as `10MB` could not be parsed.
    #[error("invalid size {input:?}: {reason}")]
    InvalidSize { input: String, reason: String },

    /// A template such as `{year}/{month}` could not be parsed or rendered.
    #[error("invalid template {template:?}: {reason}")]
    InvalidTemplate { template: String, reason: String },

    /// A path containing `~` or environment variables could not be expanded.
    #[error("cannot expand path {input:?}: {reason}")]
    PathExpansion { input: String, reason: String },

    /// A source folder is too dangerous to organize (filesystem root or home itself).
    #[error(
        "refusing to use {path} as a source folder: {reason} (pass --force if you really mean it)"
    )]
    UnsafeSource { path: PathBuf, reason: String },

    /// Reading or writing the undo journal failed.
    #[error("undo journal {path}: {source}")]
    Journal {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },

    /// The undo journal exists but cannot be understood.
    #[error("undo journal {path} is corrupt: {message}")]
    JournalCorrupt { path: PathBuf, message: String },

    /// There is no run left to undo.
    #[error("nothing to undo: no journal of a previous run was found in {0}")]
    NothingToUndo(PathBuf),

    /// The file system watcher failed.
    #[error("watcher error: {0}")]
    Watch(#[from] notify::Error),

    /// No folder to watch exists.
    #[error("none of the source folders exist, nothing to watch")]
    NothingToWatch,

    /// Generic I/O failure with the path involved.
    #[error("{path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },

    /// A platform directory (e.g. the data directory) could not be determined.
    #[error("cannot determine {0} on this system; please configure it explicitly")]
    NoPlatformDir(&'static str),
}

impl Error {
    pub(crate) fn io(path: impl Into<PathBuf>, source: std::io::Error) -> Self {
        Error::Io {
            path: path.into(),
            source,
        }
    }

    /// True for errors caused by the user's configuration (as opposed to runtime failures).
    pub fn is_config_error(&self) -> bool {
        matches!(
            self,
            Error::ConfigRead { .. }
                | Error::ConfigParse { .. }
                | Error::Invalid(_)
                | Error::InvalidDuration { .. }
                | Error::InvalidSize { .. }
                | Error::InvalidTemplate { .. }
                | Error::PathExpansion { .. }
                | Error::UnsafeSource { .. }
        )
    }
}
