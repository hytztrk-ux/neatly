//! The TOML configuration file: raw (serde) model, loading/saving and validation into
//! compiled [`Rule`]s.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use globset::GlobBuilder;
use regex::Regex;
use serde::{Deserialize, Serialize};

use crate::error::{Error, Result, ValidationIssue};
use crate::expand::{Environment, expand_path, expand_str};
use crate::filter::{DateField, Filters};
use crate::kind::FileKind;
use crate::template::Template;
use crate::units::{parse_duration, parse_size};

/// A commented example configuration, written by `neatly init`.
pub const EXAMPLE_CONFIG: &str = include_str!("example.toml");

/// Default settle delay for `watch`, in seconds.
pub const DEFAULT_SETTLE_SECONDS: u64 = 3;

/// What a rule does with a matching file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, Hash)]
#[serde(rename_all = "lowercase")]
pub enum ActionKind {
    /// Move into `destination` (optionally renaming with `rename_to`).
    #[default]
    Move,
    /// Copy into `destination` (optionally renaming with `rename_to`).
    Copy,
    /// Rename in place using `rename_to`.
    Rename,
    /// Send to the system recycle bin / trash.
    Trash,
    /// Delete permanently. Requires `allow_delete = true` on the rule.
    Delete,
    /// Leave the file alone (and stop later rules from touching it).
    Skip,
}

impl ActionKind {
    /// All actions, in display order.
    pub const ALL: [ActionKind; 6] = [
        ActionKind::Move,
        ActionKind::Copy,
        ActionKind::Rename,
        ActionKind::Trash,
        ActionKind::Delete,
        ActionKind::Skip,
    ];

    /// Lower-case name as used in the config file.
    pub fn as_str(self) -> &'static str {
        match self {
            ActionKind::Move => "move",
            ActionKind::Copy => "copy",
            ActionKind::Rename => "rename",
            ActionKind::Trash => "trash",
            ActionKind::Delete => "delete",
            ActionKind::Skip => "skip",
        }
    }
}

impl std::fmt::Display for ActionKind {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

/// What to do when the destination file already exists.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, Hash)]
#[serde(rename_all = "lowercase")]
pub enum ConflictPolicy {
    /// Add a numeric suffix: `report (1).pdf`, `report (2).pdf`, ...
    #[default]
    Rename,
    /// Leave the source file where it is.
    Skip,
    /// Replace the existing file. The replaced file is sent to the trash first, never
    /// deleted outright.
    Overwrite,
}

impl ConflictPolicy {
    /// All policies, in display order.
    pub const ALL: [ConflictPolicy; 3] = [
        ConflictPolicy::Rename,
        ConflictPolicy::Skip,
        ConflictPolicy::Overwrite,
    ];

    /// Lower-case name as used in the config file.
    pub fn as_str(self) -> &'static str {
        match self {
            ConflictPolicy::Rename => "rename",
            ConflictPolicy::Skip => "skip",
            ConflictPolicy::Overwrite => "overwrite",
        }
    }
}

fn is_default<T: Default + PartialEq>(v: &T) -> bool {
    *v == T::default()
}
fn is_true(v: &bool) -> bool {
    *v
}
fn yes() -> bool {
    true
}
fn default_settle() -> u64 {
    DEFAULT_SETTLE_SECONDS
}
fn is_default_settle(v: &u64) -> bool {
    *v == DEFAULT_SETTLE_SECONDS
}

/// Global settings (`[settings]` table).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Settings {
    /// Where undo journals are stored. Defaults to the platform data directory.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub journal_dir: Option<String>,
    /// Seconds a new file must stay unchanged before `watch` acts on it.
    #[serde(default = "default_settle", skip_serializing_if = "is_default_settle")]
    pub settle_seconds: u64,
    /// Also consider hidden files (names starting with `.`). Off by default.
    #[serde(default, skip_serializing_if = "is_default")]
    pub include_hidden: bool,
    /// Extra extensions to always ignore, in addition to the built-in temp/partial ones.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ignore_extensions: Vec<String>,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            journal_dir: None,
            settle_seconds: DEFAULT_SETTLE_SECONDS,
            include_hidden: false,
            ignore_extensions: Vec::new(),
        }
    }
}

/// One `[[rule]]` exactly as written in the config file.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct RuleConfig {
    /// Unique, human readable name.
    pub name: String,
    /// Set to false to keep the rule but ignore it.
    #[serde(default = "yes", skip_serializing_if = "is_true")]
    pub enabled: bool,
    /// Folders to organize. `~` and environment variables are expanded.
    #[serde(default)]
    pub sources: Vec<String>,
    /// Also look into sub-folders.
    #[serde(default, skip_serializing_if = "is_default")]
    pub recursive: bool,
    /// With `recursive`, how deep to go (1 = only the folder itself).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_depth: Option<usize>,

    /// Match only these extensions (without dot, case-insensitive).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub extensions: Vec<String>,
    /// Match only these kind groups.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub kinds: Vec<FileKind>,
    /// Case-insensitive glob on the file name, e.g. `*invoice*`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name_glob: Option<String>,
    /// Regular expression searched in the file name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name_regex: Option<String>,
    /// Minimum size, e.g. `10MB`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size_min: Option<String>,
    /// Maximum size, e.g. `1GiB`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size_max: Option<String>,
    /// Only files at least this old, e.g. `30d`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub older_than: Option<String>,
    /// Only files younger than this, e.g. `2h`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub newer_than: Option<String>,
    /// Which date the age filters and date placeholders use.
    #[serde(default, skip_serializing_if = "is_default")]
    pub date_field: DateField,

    /// What to do with matching files.
    #[serde(default)]
    pub action: ActionKind,
    /// Destination folder template for `move` and `copy`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub destination: Option<String>,
    /// New file name template for `rename` (optional for `move` / `copy`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rename_to: Option<String>,
    /// What to do when the destination exists.
    #[serde(default, skip_serializing_if = "is_default")]
    pub on_conflict: ConflictPolicy,
    /// Must be true for `action = "delete"`.
    #[serde(default, skip_serializing_if = "is_default")]
    pub allow_delete: bool,
}

/// The whole configuration file.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct Config {
    /// Global settings.
    #[serde(default)]
    pub settings: Settings,
    /// Rules, in priority order: the first matching rule wins.
    #[serde(default, rename = "rule")]
    pub rules: Vec<RuleConfig>,
}

impl Config {
    /// Parses TOML text. `origin` is only used in error messages.
    pub fn from_toml(text: &str, origin: &Path) -> Result<Config> {
        toml::from_str(text).map_err(|e| Error::ConfigParse {
            path: origin.to_path_buf(),
            message: e.to_string(),
        })
    }

    /// Reads and parses a config file.
    pub fn load(path: &Path) -> Result<Config> {
        let text = std::fs::read_to_string(path).map_err(|source| Error::ConfigRead {
            path: path.to_path_buf(),
            source,
        })?;
        Config::from_toml(&text, path)
    }

    /// Serializes to TOML (comments are not preserved).
    pub fn to_toml(&self) -> Result<String> {
        let body =
            toml::to_string_pretty(self).map_err(|e| Error::ConfigSerialize(e.to_string()))?;
        Ok(format!(
            "# neatly configuration. See https://github.com/hytztrk-ux/neatly for the rule reference.\n\n{body}"
        ))
    }

    /// Writes the config to `path`, creating parent folders.
    pub fn save(&self, path: &Path) -> Result<()> {
        let text = self.to_toml()?;
        if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
            std::fs::create_dir_all(parent).map_err(|e| Error::io(parent, e))?;
        }
        let tmp = path.with_extension("toml.tmp");
        std::fs::write(&tmp, text).map_err(|e| Error::io(&tmp, e))?;
        std::fs::rename(&tmp, path).map_err(|e| Error::io(path, e))?;
        Ok(())
    }
}

/// The default config file location (`<config dir>/neatly/neatly.toml`).
pub fn default_config_path() -> Option<PathBuf> {
    dirs::config_dir().map(|d| d.join("neatly").join("neatly.toml"))
}

/// The default journal folder (`<local data dir>/neatly/journal`).
pub fn default_journal_dir() -> Option<PathBuf> {
    dirs::data_local_dir().map(|d| d.join("neatly").join("journal"))
}

/// A configured source folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceDir {
    /// As written in the config.
    pub configured: String,
    /// Expanded path; canonical if the folder exists.
    pub path: PathBuf,
    /// Whether the folder existed when the config was compiled.
    pub exists: bool,
}

/// A validated, ready-to-use rule.
#[derive(Debug, Clone)]
pub struct Rule {
    /// Position in the config (0-based).
    pub index: usize,
    /// Rule name.
    pub name: String,
    /// Source folders.
    pub sources: Vec<SourceDir>,
    /// Look into sub-folders.
    pub recursive: bool,
    /// Maximum depth when recursive (1 = only the folder itself).
    pub max_depth: Option<usize>,
    /// Compiled filters.
    pub filters: Filters,
    /// Action.
    pub action: ActionKind,
    /// Destination folder template (move/copy).
    pub destination: Option<Template>,
    /// File name template (rename, optional for move/copy).
    pub rename_to: Option<Template>,
    /// Conflict policy.
    pub on_conflict: ConflictPolicy,
}

impl Rule {
    /// The folder depth limit used when scanning (1 = files directly in the source).
    pub fn depth_limit(&self) -> usize {
        if self.recursive {
            self.max_depth.unwrap_or(usize::MAX)
        } else {
            1
        }
    }
}

/// Options that influence validation.
pub struct CompileOptions<'a> {
    /// Home directory and environment variables.
    pub env: &'a dyn Environment,
    /// Allow a filesystem root or the home folder itself as a source.
    pub force: bool,
}

/// A validated configuration.
#[derive(Debug, Clone)]
pub struct CompiledConfig {
    /// The raw settings.
    pub settings: Settings,
    /// Enabled rules, in priority order.
    pub rules: Vec<Rule>,
    /// Lower-case extensions that are always ignored.
    pub ignore_extensions: Vec<String>,
    /// Non-fatal problems (e.g. a missing source folder).
    pub warnings: Vec<ValidationIssue>,
}

/// Extensions of files that are still being written (downloads in progress, editor temp files).
pub const TEMP_EXTENSIONS: &[&str] = &[
    "crdownload",
    "part",
    "partial",
    "tmp",
    "temp",
    "download",
    "opdownload",
    "!ut",
    "!qb",
    "swp",
    "lock",
];

fn canonical_or(path: &Path) -> (PathBuf, bool) {
    match dunce::canonicalize(path) {
        Ok(p) if p.is_dir() => (p, true),
        _ => (path.to_path_buf(), false),
    }
}

/// Checks that `path` is not a filesystem root or the home folder itself.
pub fn check_source_safety(path: &Path, env: &dyn Environment) -> std::result::Result<(), String> {
    let canon = dunce::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    if canon.parent().is_none() {
        return Err("it is a filesystem root".into());
    }
    if let Some(home) = env.home_dir() {
        let home = dunce::canonicalize(&home).unwrap_or(home);
        if home == canon {
            return Err(
                "it is your home folder itself (organize sub-folders such as ~/Downloads instead)"
                    .into(),
            );
        }
    }
    Ok(())
}

impl Config {
    /// Validates the configuration and compiles it into rules.
    ///
    /// All problems are collected and returned together as [`Error::Invalid`]; a source
    /// that is a filesystem root or the home folder is reported as [`Error::UnsafeSource`]
    /// unless `force` is set.
    pub fn compile(&self, opts: &CompileOptions<'_>) -> Result<CompiledConfig> {
        let mut issues = Vec::new();
        let mut warnings = Vec::new();
        let mut rules = Vec::new();
        let mut names = HashSet::new();

        if let Some(jd) = &self.settings.journal_dir
            && let Err(e) = expand_path(jd, opts.env)
        {
            issues.push(ValidationIssue::new(None, "settings.journal_dir", e));
        }
        let mut ignore_extensions: Vec<String> =
            TEMP_EXTENSIONS.iter().map(|s| (*s).to_owned()).collect();
        for e in &self.settings.ignore_extensions {
            ignore_extensions.push(normalize_ext(e));
        }

        if self.rules.is_empty() {
            warnings.push(ValidationIssue::new(
                None,
                "rule",
                "the config has no rules, so nothing will happen",
            ));
        }

        for (index, rc) in self.rules.iter().enumerate() {
            let label = if rc.name.trim().is_empty() {
                format!("#{}", index + 1)
            } else {
                rc.name.clone()
            };
            let rl = Some(label.as_str());
            let before = issues.len();
            if rc.name.trim().is_empty() {
                issues.push(ValidationIssue::new(rl, "name", "every rule needs a name"));
            } else if !names.insert(rc.name.trim().to_lowercase()) {
                issues.push(ValidationIssue::new(
                    rl,
                    "name",
                    "rule names must be unique",
                ));
            }

            // Sources.
            let mut sources = Vec::new();
            if rc.sources.is_empty() {
                issues.push(ValidationIssue::new(
                    rl,
                    "sources",
                    "add at least one source folder, e.g. sources = [\"~/Downloads\"]",
                ));
            }
            for s in &rc.sources {
                match expand_path(s, opts.env) {
                    Ok(p) if p.is_relative() => issues.push(ValidationIssue::new(
                        rl,
                        "sources",
                        format!("{s:?} must be an absolute path (or start with ~)"),
                    )),
                    Ok(p) => {
                        let (path, exists) = canonical_or(&p);
                        if !exists && rc.enabled {
                            warnings.push(ValidationIssue::new(
                                rl,
                                "sources",
                                format!(
                                    "folder {} does not exist (yet); it will be skipped",
                                    p.display()
                                ),
                            ));
                        }
                        if !opts.force
                            && let Err(reason) = check_source_safety(&path, opts.env)
                        {
                            return Err(Error::UnsafeSource { path, reason });
                        }
                        sources.push(SourceDir {
                            configured: s.clone(),
                            path,
                            exists,
                        });
                    }
                    Err(e) => issues.push(ValidationIssue::new(rl, "sources", e)),
                }
            }
            if let Some(d) = rc.max_depth {
                if d == 0 {
                    issues.push(ValidationIssue::new(
                        rl,
                        "max_depth",
                        "must be at least 1 (1 = only the folder itself)",
                    ));
                } else if !rc.recursive {
                    warnings.push(ValidationIssue::new(
                        rl,
                        "max_depth",
                        "has no effect unless recursive = true",
                    ));
                }
            }

            // Filters.
            let mut filters = Filters {
                extensions: rc.extensions.iter().map(|e| normalize_ext(e)).collect(),
                kinds: rc.kinds.clone(),
                date_field: rc.date_field,
                ..Default::default()
            };
            if filters.extensions.iter().any(|e| e.is_empty()) {
                issues.push(ValidationIssue::new(
                    rl,
                    "extensions",
                    "contains an empty extension",
                ));
            }
            if let Some(g) = &rc.name_glob {
                match GlobBuilder::new(g)
                    .case_insensitive(true)
                    .literal_separator(true)
                    .build()
                {
                    Ok(glob) => filters.name_glob = Some(glob.compile_matcher()),
                    Err(e) => issues.push(ValidationIssue::new(rl, "name_glob", e.to_string())),
                }
            }
            if let Some(r) = &rc.name_regex {
                match Regex::new(r) {
                    Ok(re) => filters.name_regex = Some(re),
                    Err(e) => issues.push(ValidationIssue::new(rl, "name_regex", e.to_string())),
                }
            }
            for (field, value, slot) in [
                ("size_min", &rc.size_min, &mut filters.size_min),
                ("size_max", &rc.size_max, &mut filters.size_max),
            ] {
                if let Some(v) = value {
                    match parse_size(v) {
                        Ok(n) => *slot = Some(n),
                        Err(e) => issues.push(ValidationIssue::new(rl, field, e.to_string())),
                    }
                }
            }
            if let (Some(a), Some(b)) = (filters.size_min, filters.size_max)
                && a > b
            {
                issues.push(ValidationIssue::new(
                    rl,
                    "size_min",
                    "is larger than size_max",
                ));
            }
            for (field, value, slot) in [
                ("older_than", &rc.older_than, &mut filters.older_than),
                ("newer_than", &rc.newer_than, &mut filters.newer_than),
            ] {
                if let Some(v) = value {
                    match parse_duration(v) {
                        Ok(d) => *slot = Some(d),
                        Err(e) => issues.push(ValidationIssue::new(rl, field, e.to_string())),
                    }
                }
            }
            if let (Some(o), Some(n)) = (filters.older_than, filters.newer_than)
                && o >= n
            {
                issues.push(ValidationIssue::new(
                    rl,
                    "older_than",
                    "must be shorter than newer_than, otherwise nothing can match",
                ));
            }

            // Action.
            let mut destination = None;
            let mut rename_to = None;
            if let Some(d) = &rc.destination {
                match expand_str(d, opts.env, true) {
                    Ok(expanded) => match Template::parse(&expanded) {
                        Ok(t) => destination = Some(t),
                        Err(e) => {
                            issues.push(ValidationIssue::new(rl, "destination", e.to_string()))
                        }
                    },
                    Err(e) => issues.push(ValidationIssue::new(rl, "destination", e)),
                }
            }
            if let Some(r) = &rc.rename_to {
                match Template::parse(r) {
                    Ok(t) if t.has_path_separator() => issues.push(ValidationIssue::new(
                        rl,
                        "rename_to",
                        "must be a file name without / or \\ (use destination to choose a folder)",
                    )),
                    Ok(t) => rename_to = Some(t),
                    Err(e) => issues.push(ValidationIssue::new(rl, "rename_to", e.to_string())),
                }
            }
            match rc.action {
                ActionKind::Move | ActionKind::Copy => {
                    if rc.destination.is_none() {
                        issues.push(ValidationIssue::new(
                            rl,
                            "destination",
                            format!("action \"{}\" needs a destination folder", rc.action),
                        ));
                    }
                }
                ActionKind::Rename => {
                    if rc.rename_to.is_none() {
                        issues.push(ValidationIssue::new(
                            rl,
                            "rename_to",
                            "action \"rename\" needs a rename_to template, e.g. \"{date}_{name}.{ext}\"",
                        ));
                    }
                    if rc.destination.is_some() {
                        issues.push(ValidationIssue::new(
                            rl,
                            "destination",
                            "action \"rename\" keeps files in their folder; use action = \"move\" together with rename_to to move and rename",
                        ));
                    }
                }
                ActionKind::Trash | ActionKind::Delete | ActionKind::Skip => {
                    if rc.destination.is_some() || rc.rename_to.is_some() {
                        warnings.push(ValidationIssue::new(
                            rl,
                            "destination",
                            format!(
                                "destination and rename_to are ignored for action \"{}\"",
                                rc.action
                            ),
                        ));
                    }
                }
            }
            if rc.action == ActionKind::Delete && !rc.allow_delete {
                issues.push(ValidationIssue::new(
                    rl,
                    "allow_delete",
                    "action \"delete\" removes files permanently; set allow_delete = true to confirm, or use action = \"trash\"",
                ));
            }
            if rc.allow_delete && rc.action != ActionKind::Delete {
                warnings.push(ValidationIssue::new(
                    rl,
                    "allow_delete",
                    "has no effect unless action = \"delete\"",
                ));
            }
            if rc.on_conflict != ConflictPolicy::Rename
                && !matches!(
                    rc.action,
                    ActionKind::Move | ActionKind::Copy | ActionKind::Rename
                )
            {
                warnings.push(ValidationIssue::new(
                    rl,
                    "on_conflict",
                    format!("has no effect for action \"{}\"", rc.action),
                ));
            }

            if issues.len() == before && rc.enabled {
                rules.push(Rule {
                    index,
                    name: rc.name.trim().to_owned(),
                    sources,
                    recursive: rc.recursive,
                    max_depth: rc.max_depth,
                    filters,
                    action: rc.action,
                    destination,
                    rename_to,
                    on_conflict: rc.on_conflict,
                });
            }
        }

        if !issues.is_empty() {
            return Err(Error::Invalid(issues));
        }
        Ok(CompiledConfig {
            settings: self.settings.clone(),
            rules,
            ignore_extensions,
            warnings,
        })
    }
}

fn normalize_ext(e: &str) -> String {
    e.trim().trim_start_matches('.').to_lowercase()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::expand::tests::FakeEnv;
    use std::collections::HashMap;

    fn env(home: &Path) -> FakeEnv {
        FakeEnv {
            home: Some(home.to_path_buf()),
            vars: HashMap::new(),
        }
    }

    fn compile(text: &str, home: &Path) -> Result<CompiledConfig> {
        let cfg = Config::from_toml(text, Path::new("test.toml"))?;
        cfg.compile(&CompileOptions {
            env: &env(home),
            force: false,
        })
    }

    #[test]
    fn example_config_parses_and_validates() {
        let home = tempfile::tempdir().unwrap();
        let cfg = Config::from_toml(EXAMPLE_CONFIG, Path::new("example")).unwrap();
        assert!(cfg.rules.len() >= 5);
        let compiled = cfg
            .compile(&CompileOptions {
                env: &env(home.path()),
                force: false,
            })
            .unwrap();
        assert!(!compiled.rules.is_empty());
    }

    #[test]
    fn example_config_matches_repository_copy() {
        let repo_copy = include_str!("../../../neatly.example.toml");
        assert_eq!(
            repo_copy, EXAMPLE_CONFIG,
            "keep neatly.example.toml in sync"
        );
    }

    #[test]
    fn unknown_keys_are_rejected() {
        let home = tempfile::tempdir().unwrap();
        let err = compile(
            r#"
            [[rule]]
            name = "x"
            sources = ["~/D"]
            action = "trash"
            olderthan = "3d"
            "#,
            home.path(),
        )
        .unwrap_err();
        assert!(matches!(err, Error::ConfigParse { .. }));
        assert!(err.to_string().contains("olderthan"), "{err}");
    }

    #[test]
    fn collects_all_problems() {
        let home = tempfile::tempdir().unwrap();
        let err = compile(
            r#"
            [[rule]]
            name = "bad"
            sources = ["relative/path"]
            action = "move"
            older_than = "3 parsecs"
            size_min = "1GB"
            size_max = "1MB"
            name_regex = "("

            [[rule]]
            name = "bad"
            sources = ["~/x"]
            action = "delete"

            [[rule]]
            name = "ren"
            sources = ["~/x"]
            action = "rename"
            rename_to = "sub/{name}"
            "#,
            home.path(),
        )
        .unwrap_err();
        let Error::Invalid(issues) = err else {
            panic!("expected Invalid, got {err:?}")
        };
        let fields: Vec<&str> = issues.iter().map(|i| i.field.as_str()).collect();
        for f in [
            "sources",
            "destination",
            "older_than",
            "size_min",
            "name_regex",
            "name",
            "allow_delete",
            "rename_to",
        ] {
            assert!(fields.contains(&f), "missing issue for {f}: {issues:?}");
        }
    }

    #[test]
    fn refuses_home_and_root_unless_forced() {
        let home = tempfile::tempdir().unwrap();
        let text = r#"
            [[rule]]
            name = "all"
            sources = ["~"]
            action = "trash"
        "#;
        let err = compile(text, home.path()).unwrap_err();
        assert!(matches!(err, Error::UnsafeSource { .. }), "{err:?}");

        let root = if cfg!(windows) { "C:\\\\" } else { "/" };
        let text_root =
            format!("[[rule]]\nname = \"root\"\nsources = [\"{root}\"]\naction = \"trash\"\n");
        let err = compile(&text_root, home.path()).unwrap_err();
        assert!(matches!(err, Error::UnsafeSource { .. }), "{err:?}");

        let cfg = Config::from_toml(text, Path::new("t")).unwrap();
        assert!(
            cfg.compile(&CompileOptions {
                env: &env(home.path()),
                force: true
            })
            .is_ok()
        );
    }

    #[test]
    fn disabled_rules_are_validated_but_not_compiled() {
        let home = tempfile::tempdir().unwrap();
        let c = compile(
            r#"
            [[rule]]
            name = "off"
            enabled = false
            sources = ["~/x"]
            action = "trash"
            "#,
            home.path(),
        )
        .unwrap();
        assert!(c.rules.is_empty());
    }

    #[test]
    fn roundtrip_save_and_load() {
        let dir = tempfile::tempdir().unwrap();
        let cfg = Config::from_toml(EXAMPLE_CONFIG, Path::new("e")).unwrap();
        let path = dir.path().join("sub").join("neatly.toml");
        cfg.save(&path).unwrap();
        let back = Config::load(&path).unwrap();
        assert_eq!(cfg, back);
    }
}
