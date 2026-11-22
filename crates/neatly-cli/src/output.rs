//! Human readable output for the CLI.

use std::io::IsTerminal;
use std::path::{Path, PathBuf};

use neatly_core::exec::ActionResult;
use neatly_core::paths::display_path;
use neatly_core::units::format_size;
use neatly_core::{ActionKind, Outcome, Plan, PlanNote, PlannedAction, RunReport, UndoReport};

/// Minimal ANSI styling that switches itself off for pipes and `NO_COLOR`.
#[derive(Clone, Copy)]
pub struct Style {
    on: bool,
}

impl Style {
    pub fn detect(disabled: bool) -> Style {
        let on =
            !disabled && std::env::var_os("NO_COLOR").is_none() && std::io::stdout().is_terminal();
        Style { on }
    }
    fn paint(&self, code: &str, s: &str) -> String {
        if self.on {
            format!("\x1b[{code}m{s}\x1b[0m")
        } else {
            s.to_owned()
        }
    }
    pub fn bold(&self, s: &str) -> String {
        self.paint("1", s)
    }
    pub fn dim(&self, s: &str) -> String {
        self.paint("2", s)
    }
    pub fn green(&self, s: &str) -> String {
        self.paint("32", s)
    }
    pub fn yellow(&self, s: &str) -> String {
        self.paint("33", s)
    }
    pub fn red(&self, s: &str) -> String {
        self.paint("31", s)
    }
    pub fn cyan(&self, s: &str) -> String {
        self.paint("36", s)
    }
}

/// Formats paths relative to the home folder.
pub struct Printer {
    pub style: Style,
    pub home: Option<PathBuf>,
}

impl Printer {
    pub fn path(&self, p: &Path) -> String {
        display_path(p, self.home.as_deref())
    }

    fn verb(&self, kind: ActionKind, width: usize) -> String {
        let s = format!("{:<width$}", kind.as_str());
        match kind {
            ActionKind::Move | ActionKind::Rename => self.style.cyan(&s),
            ActionKind::Copy => self.style.green(&s),
            ActionKind::Trash => self.style.yellow(&s),
            ActionKind::Delete => self.style.red(&s),
            ActionKind::Skip => self.style.dim(&s),
        }
    }

    fn note(&self, a: &PlannedAction) -> Option<String> {
        match &a.note {
            Some(PlanNote::RenamedToAvoidConflict { wanted }) => Some(format!(
                "{} already exists, using a numbered name",
                self.path(wanted)
            )),
            Some(PlanNote::WillReplaceExisting) => {
                Some("replaces the existing file (old one goes to the trash)".to_owned())
            }
            Some(PlanNote::DestinationExists) => Some(format!(
                "skipped: {} already exists",
                a.destination
                    .as_deref()
                    .map(|d| self.path(d))
                    .unwrap_or_default()
            )),
            None => None,
        }
    }

    fn action_lines(&self, a: &PlannedAction, verb: String) -> Vec<String> {
        let mut lines = vec![format!(
            "  {verb} {}  {}",
            self.path(&a.source),
            self.style.dim(&format!("({})", format_size(a.size)))
        )];
        if a.action != ActionKind::Skip
            && let Some(d) = &a.destination
        {
            lines.push(format!(
                "  {:<7} {} {}",
                "",
                self.style.dim("->"),
                self.path(d)
            ));
        }
        if let Some(n) = self.note(a) {
            lines.push(format!("  {:<7} {}", "", self.style.yellow(&n)));
        }
        lines
    }

    pub fn plan(&self, plan: &Plan, config: &Path) {
        let counts = plan.counts();
        let summary: Vec<String> = counts
            .iter()
            .filter(|(k, _)| **k != "skip")
            .map(|(k, n)| format!("{n} {k}"))
            .collect();
        let skipped = counts.get("skip").copied().unwrap_or(0);
        println!(
            "{} {}",
            self.style.bold("Plan for"),
            self.style.bold(&self.path(config))
        );
        if plan.actions.is_empty() {
            println!("\nNothing to do: no file matches any rule.");
        } else {
            let mut current: Option<usize> = None;
            for a in &plan.actions {
                if current != Some(a.rule_index) {
                    current = Some(a.rule_index);
                    println!("\n{}", self.style.bold(&a.rule));
                }
                for l in self.action_lines(a, self.verb(a.action, 7)) {
                    println!("{l}");
                }
            }
            println!();
            let changes = plan.change_count();
            print!("{} change(s)", self.style.bold(&changes.to_string()));
            if !summary.is_empty() {
                print!(" ({})", summary.join(", "));
            }
            if skipped > 0 {
                print!(", {skipped} skipped");
            }
            println!(".");
        }
        self.warnings(&plan.warnings);
        if plan.change_count() > 0 {
            println!(
                "{}",
                self.style
                    .dim("Nothing has been changed. Run `neatly run` to apply this plan.")
            );
        }
    }

    pub fn warnings(&self, warnings: &[String]) {
        if warnings.is_empty() {
            return;
        }
        println!();
        for w in warnings {
            println!("{} {w}", self.style.yellow("warning:"));
        }
    }

    pub fn result_line(&self, r: &ActionResult) -> Vec<String> {
        let a = &r.action;
        match &r.outcome {
            Outcome::Done {
                destination,
                replaced_existing,
            } => {
                let past = match a.action {
                    ActionKind::Move => "moved",
                    ActionKind::Copy => "copied",
                    ActionKind::Rename => "renamed",
                    ActionKind::Trash => "trashed",
                    ActionKind::Delete => "deleted",
                    ActionKind::Skip => "skipped",
                };
                let verb = match a.action {
                    ActionKind::Skip => self.style.dim(&format!("{past:<8}")),
                    ActionKind::Delete => self.style.red(&format!("{past:<8}")),
                    ActionKind::Trash => self.style.yellow(&format!("{past:<8}")),
                    _ => self.style.green(&format!("{past:<8}")),
                };
                let mut v = vec![format!("  {verb} {}", self.path(&a.source))];
                if let Some(d) = destination {
                    v.push(format!(
                        "  {:<8} {} {}",
                        "",
                        self.style.dim("->"),
                        self.path(d)
                    ));
                }
                if *replaced_existing {
                    v.push(format!(
                        "  {:<8} {}",
                        "",
                        self.style
                            .yellow("the previous file was moved to the trash")
                    ));
                }
                v
            }
            Outcome::Skipped { reason } => vec![format!(
                "  {} {}  {}",
                self.style.dim(&format!("{:<8}", "skipped")),
                self.path(&a.source),
                self.style.dim(reason)
            )],
            Outcome::Failed { error } => vec![format!(
                "  {} {}  {}",
                self.style.red(&format!("{:<8}", "FAILED")),
                self.path(&a.source),
                self.style.red(error)
            )],
        }
    }

    pub fn report(&self, report: &RunReport) {
        let mut current: Option<usize> = None;
        for r in &report.results {
            if r.action.action == ActionKind::Skip && matches!(r.outcome, Outcome::Done { .. }) {
                continue; // explicit skip rules are noise after a run
            }
            if current != Some(r.action.rule_index) {
                current = Some(r.action.rule_index);
                println!("\n{}", self.style.bold(&r.action.rule));
            }
            for l in self.result_line(r) {
                println!("{l}");
            }
        }
        println!();
        let failed = report.failed();
        let line = format!(
            "{} done, {} skipped, {} failed.",
            report.done(),
            report.skipped(),
            failed
        );
        if failed > 0 {
            println!("{}", self.style.red(&line));
        } else {
            println!("{}", self.style.green(&line));
        }
        if let Some(j) = &report.journal {
            println!(
                "{}",
                self.style.dim(&format!(
                    "Journal: {}. Run `neatly undo` to reverse this run.",
                    self.path(j)
                ))
            );
        }
    }

    pub fn undo(&self, u: &UndoReport) {
        println!(
            "{}",
            self.style.bold(&format!(
                "Undoing the run recorded in {}",
                self.path(&u.journal)
            ))
        );
        for r in &u.restored {
            println!(
                "  {} {}\n  {:<8} {} {}",
                self.style.green(&format!("{:<8}", "restored")),
                self.path(&r.to),
                "",
                self.style.dim("<-"),
                self.path(&r.from)
            );
        }
        for c in &u.removed_copies {
            println!(
                "  {} {}",
                self.style.green(&format!("{:<8}", "removed")),
                self.path(c)
            );
        }
        for n in &u.not_restorable {
            println!(
                "  {} {}  {}",
                self.style.yellow(&format!("{:<8}", "note")),
                self.path(&n.path),
                self.style.yellow(&n.reason)
            );
        }
        for f in &u.failed {
            println!(
                "  {} {}  {}",
                self.style.red(&format!("{:<8}", "FAILED")),
                self.path(&f.path),
                self.style.red(&f.reason)
            );
        }
        println!();
        let line = format!(
            "{} restored, {} copies removed, {} not restorable by neatly, {} failed.",
            u.restored.len(),
            u.removed_copies.len(),
            u.not_restorable.len(),
            u.failed.len()
        );
        if u.failed.is_empty() {
            println!("{}", self.style.green(&line));
        } else {
            println!("{}", self.style.red(&line));
        }
    }
}
