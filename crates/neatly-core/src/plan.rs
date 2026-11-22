//! Planning: turning rules and the current state of the source folders into a list of
//! intended actions. Planning only reads the file system; it never changes anything.

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use chrono::{DateTime, Local};
use serde::{Deserialize, Serialize};
use walkdir::WalkDir;

use crate::config::{ActionKind, CompiledConfig, ConflictPolicy, Rule};
use crate::filter::FileInfo;
use crate::paths::{exists_no_follow, numbered_alternative};
use crate::template::TemplateContext;

/// Why a planned action differs from the plain rule outcome.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum PlanNote {
    /// The wanted destination was taken, so a numbered name is used instead.
    RenamedToAvoidConflict {
        /// The destination the rule asked for.
        wanted: PathBuf,
    },
    /// The destination exists and will be replaced (the old file goes to the trash).
    WillReplaceExisting,
    /// The destination exists and the rule's policy is `skip`.
    DestinationExists,
}

/// One intended operation on one file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlannedAction {
    /// Name of the rule that matched.
    pub rule: String,
    /// Position of that rule in the config (0-based).
    pub rule_index: usize,
    /// What will be done. A conflict with policy `skip` turns any action into `skip`.
    pub action: ActionKind,
    /// The file.
    pub source: PathBuf,
    /// Where the file goes (move, copy, rename).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub destination: Option<PathBuf>,
    /// The rule's conflict policy (applied again at execution time).
    pub on_conflict: ConflictPolicy,
    /// Extra information about the decision.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<PlanNote>,
    /// File size in bytes when planned.
    pub size: u64,
}

impl PlannedAction {
    /// True for actions that change something on disk.
    pub fn changes_anything(&self) -> bool {
        self.action != ActionKind::Skip
    }
}

/// The result of planning.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Plan {
    /// When the plan was built.
    pub generated_at: Option<DateTime<Local>>,
    /// Intended operations, grouped by rule (config order) and sorted by path.
    pub actions: Vec<PlannedAction>,
    /// Problems found while scanning (unreadable folders, missing sources, ...).
    pub warnings: Vec<String>,
}

impl Plan {
    /// Number of actions per action kind.
    pub fn counts(&self) -> BTreeMap<&'static str, usize> {
        let mut m = BTreeMap::new();
        for a in &self.actions {
            *m.entry(a.action.as_str()).or_insert(0) += 1;
        }
        m
    }

    /// Number of actions that would change something.
    pub fn change_count(&self) -> usize {
        self.actions.iter().filter(|a| a.changes_anything()).count()
    }

    /// True if nothing would change.
    pub fn is_empty(&self) -> bool {
        self.change_count() == 0
    }
}

/// Built-in junk files that are never touched.
const SYSTEM_FILES: &[&str] = &[
    "desktop.ini",
    "thumbs.db",
    ".ds_store",
    "icon\r",
    ".localized",
];

/// Builds plans for a compiled configuration.
pub struct Planner<'a> {
    config: &'a CompiledConfig,
    protected: &'a [PathBuf],
    now: SystemTime,
}

struct Candidate {
    /// Canonical path of the file.
    path: PathBuf,
}

impl<'a> Planner<'a> {
    /// `protected` paths (canonical) are never acted on: a file equal to one of them, or
    /// inside one of them, is ignored.
    pub fn new(config: &'a CompiledConfig, protected: &'a [PathBuf], now: SystemTime) -> Self {
        Planner {
            config,
            protected,
            now,
        }
    }

    /// Scans every source folder of every enabled rule.
    pub fn plan_all(&self) -> Plan {
        let mut warnings = Vec::new();
        let mut files = BTreeSet::new();
        // Deepest scan needed per source root.
        let mut roots: BTreeMap<PathBuf, usize> = BTreeMap::new();
        for rule in &self.config.rules {
            for src in &rule.sources {
                match dunce::canonicalize(&src.path) {
                    Ok(p) if p.is_dir() => {
                        let e = roots.entry(p).or_insert(0);
                        *e = (*e).max(rule.depth_limit());
                    }
                    _ => {
                        let msg = format!(
                            "source folder {} of rule \"{}\" does not exist; skipped",
                            src.path.display(),
                            rule.name
                        );
                        if !warnings.contains(&msg) {
                            warnings.push(msg);
                        }
                    }
                }
            }
        }
        let include_hidden = self.config.settings.include_hidden;
        for (root, depth) in &roots {
            let walker = WalkDir::new(root)
                .min_depth(1)
                .max_depth(*depth)
                .follow_links(false)
                .sort_by_file_name()
                .into_iter()
                .filter_entry(|e| {
                    include_hidden || e.depth() == 0 || !is_hidden_name(e.file_name())
                });
            for entry in walker {
                match entry {
                    Ok(e) if e.file_type().is_file() => {
                        files.insert(e.into_path());
                    }
                    Ok(_) => {}
                    Err(err) => warnings.push(format!("cannot read {err}")),
                }
            }
        }
        let candidates = files.into_iter().map(|path| Candidate { path }).collect();
        self.plan_candidates(candidates, warnings)
    }

    /// Plans only the given files (used by the watcher). Paths outside every source
    /// folder are ignored.
    pub fn plan_paths(&self, paths: &[PathBuf]) -> Plan {
        let mut set = BTreeSet::new();
        for p in paths {
            let Some(parent) = p.parent() else { continue };
            let Some(name) = p.file_name() else { continue };
            if let Ok(cp) = dunce::canonicalize(parent) {
                set.insert(cp.join(name));
            }
        }
        let candidates = set.into_iter().map(|path| Candidate { path }).collect();
        self.plan_candidates(candidates, Vec::new())
    }

    fn is_protected(&self, path: &Path) -> bool {
        self.protected
            .iter()
            .any(|p| path == p || path.starts_with(p))
    }

    fn is_ignored_name(&self, name: &str) -> bool {
        let lower = name.to_lowercase();
        if SYSTEM_FILES.contains(&lower.as_str()) {
            return true;
        }
        if lower.starts_with("~$") || lower.starts_with(".~lock.") {
            return true;
        }
        if !self.config.settings.include_hidden && name.starts_with('.') {
            return true;
        }
        self.config
            .ignore_extensions
            .iter()
            .any(|e| lower.ends_with(&format!(".{e}")))
    }

    /// Finds the source root of `rule` that contains `path` within the depth limit.
    fn scope_root<'r>(
        &self,
        rule: &'r Rule,
        path: &Path,
        roots: &'r [Option<PathBuf>],
    ) -> Option<&'r Path> {
        let parent = path.parent()?;
        for root in roots.iter().flatten() {
            if let Ok(rel) = parent.strip_prefix(root) {
                let depth = rel.components().count() + 1;
                if depth > rule.depth_limit() {
                    continue;
                }
                if !self.config.settings.include_hidden
                    && rel.components().any(|c| is_hidden_name(c.as_os_str()))
                {
                    continue;
                }
                return Some(root.as_path());
            }
        }
        None
    }

    fn plan_candidates(&self, candidates: Vec<Candidate>, mut warnings: Vec<String>) -> Plan {
        // Canonical roots per rule, resolved once.
        let rule_roots: Vec<Vec<Option<PathBuf>>> = self
            .config
            .rules
            .iter()
            .map(|r| {
                r.sources
                    .iter()
                    .map(|s| dunce::canonicalize(&s.path).ok().filter(|p| p.is_dir()))
                    .collect()
            })
            .collect();

        let mut taken: HashSet<PathBuf> = HashSet::new();
        let mut actions = Vec::new();

        for cand in candidates {
            let path = cand.path;
            let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
                warnings.push(format!(
                    "skipping {}: file name is not valid UTF-8",
                    path.display()
                ));
                continue;
            };
            if self.is_ignored_name(name) || self.is_protected(&path) {
                continue;
            }
            let info = match FileInfo::from_path(&path) {
                Ok(Some(info)) => info,
                Ok(None) => continue, // directory, symlink, special file
                Err(_) => continue,   // vanished meanwhile
            };
            // Make sure the canonical parent is really inside a source: this rejects
            // anything reached through a symlinked folder.
            let Some(real_parent) = path.parent().and_then(|p| dunce::canonicalize(p).ok()) else {
                continue;
            };
            if Some(real_parent.as_path()) != path.parent() {
                continue;
            }

            let mut chosen = None;
            for (rule, roots) in self.config.rules.iter().zip(&rule_roots) {
                if let Some(root) = self.scope_root(rule, &path, roots)
                    && rule.filters.matches(&info, self.now)
                {
                    chosen = Some((rule, root.to_path_buf()));
                    break;
                }
            }
            let Some((rule, root)) = chosen else { continue };

            match self.build_action(rule, &root, &info, &mut taken) {
                Ok(Some(a)) => actions.push(a),
                Ok(None) => {}
                Err(msg) => warnings.push(format!(
                    "rule \"{}\" cannot handle {}: {msg}",
                    rule.name,
                    path.display()
                )),
            }
        }
        actions.sort_by(|a, b| (a.rule_index, &a.source).cmp(&(b.rule_index, &b.source)));
        Plan {
            generated_at: Some(Local::now()),
            actions,
            warnings,
        }
    }

    fn build_action(
        &self,
        rule: &Rule,
        root: &Path,
        info: &FileInfo,
        taken: &mut HashSet<PathBuf>,
    ) -> Result<Option<PlannedAction>, String> {
        let base = PlannedAction {
            rule: rule.name.clone(),
            rule_index: rule.index,
            action: rule.action,
            source: info.path.clone(),
            destination: None,
            on_conflict: rule.on_conflict,
            note: None,
            size: info.size,
        };
        let Some(wanted) = self.destination_for(rule, root, info)? else {
            return Ok(Some(base));
        };
        if wanted == info.path {
            // Already where it belongs.
            return Ok(None);
        }
        if self.is_protected(&wanted) {
            return Err(format!(
                "destination {} is a protected neatly file",
                wanted.display()
            ));
        }
        // A destination that is the very same file (e.g. a case-only rename on a
        // case-insensitive file system) is not a conflict.
        let same_file = same_file::is_same_file(&info.path, &wanted).unwrap_or(false);
        let occupied =
            |p: &Path, taken: &HashSet<PathBuf>| taken.contains(p) || exists_no_follow(p);

        let mut action = base;
        let mut dest = wanted.clone();
        if !same_file && occupied(&wanted, taken) {
            let existing_is_file = std::fs::symlink_metadata(&wanted)
                .map(|m| m.file_type().is_file())
                .unwrap_or(false);
            let policy = rule.on_conflict;
            if policy == ConflictPolicy::Skip {
                action.action = ActionKind::Skip;
                action.destination = Some(wanted);
                action.note = Some(PlanNote::DestinationExists);
                return Ok(Some(action));
            }
            if policy == ConflictPolicy::Overwrite && existing_is_file && !taken.contains(&wanted) {
                action.note = Some(PlanNote::WillReplaceExisting);
            } else {
                dest = numbered_alternative(&wanted, |p| !occupied(p, taken))
                    .ok_or_else(|| "no free numbered name found".to_owned())?;
                action.note = Some(PlanNote::RenamedToAvoidConflict { wanted });
            }
        }
        taken.insert(dest.clone());
        action.destination = Some(dest);
        Ok(Some(action))
    }

    /// Computes where `info` should go according to `rule` (before conflict handling).
    pub fn destination_for(
        &self,
        rule: &Rule,
        root: &Path,
        info: &FileInfo,
    ) -> Result<Option<PathBuf>, String> {
        let date = info
            .date(rule.filters.date_field)
            .or(info.modified)
            .unwrap_or(self.now);
        let kind = info.kind().map(|k| k.as_str()).unwrap_or("other");
        let ctx = TemplateContext {
            date: DateTime::<Local>::from(date),
            name: &info.stem,
            ext: &info.ext,
            filename: &info.file_name,
            kind,
            rule: &rule.name,
        };
        let file_name = |default: &str| -> Result<String, String> {
            let n = match &rule.rename_to {
                Some(t) => t.render_file_name(&ctx),
                None => default.to_owned(),
            };
            if n.is_empty() || n == "." || n == ".." {
                return Err(format!("rename_to produced an invalid file name {n:?}"));
            }
            Ok(n)
        };
        let parent = info.path.parent().unwrap_or(root);
        match rule.action {
            ActionKind::Move | ActionKind::Copy => {
                let Some(t) = &rule.destination else {
                    return Err("no destination configured".into());
                };
                let rendered = PathBuf::from(t.render(&ctx));
                let dir = if rendered.is_relative() {
                    root.join(rendered)
                } else {
                    rendered
                };
                let dir = normalize(&dir);
                Ok(Some(dir.join(file_name(&info.file_name)?)))
            }
            ActionKind::Rename => Ok(Some(parent.join(file_name(&info.file_name)?))),
            ActionKind::Trash | ActionKind::Delete | ActionKind::Skip => Ok(None),
        }
    }
}

/// Lexically resolves `.` and `..` components and canonicalizes the existing prefix.
fn normalize(path: &Path) -> PathBuf {
    use std::path::Component;
    let mut out = PathBuf::new();
    for c in path.components() {
        match c {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            other => out.push(other.as_os_str()),
        }
    }
    crate::paths::canonicalize_lossy(&out)
}

fn is_hidden_name(name: &std::ffi::OsStr) -> bool {
    name.to_str()
        .is_some_and(|n| n.starts_with('.') && n != "." && n != "..")
}
