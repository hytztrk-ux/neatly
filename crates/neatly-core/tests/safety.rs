//! Tests of the safety rules: nothing outside the sources, no symlink escapes, protected
//! config/journal files, and refusal of dangerous source folders.

mod common;

use std::fs;
use std::path::Path;

use common::*;
use neatly_core::{Config, Engine, Error};

const TRASH_ALL_TXT: &str = r#"
[[rule]]
name = "All txt"
sources = ["~/Downloads"]
recursive = true
extensions = ["txt"]
action = "trash"
"#;

#[test]
fn files_outside_the_sources_are_never_touched() {
    let sb = Sandbox::new();
    sb.file("Downloads/in.txt", "x");
    sb.file("Documents/out.txt", "x");
    sb.file("outside.txt", "x");
    let engine = sb.engine(TRASH_ALL_TXT);
    let report = engine.run(&engine.plan());
    assert_eq!(report.done(), 1);
    assert!(sb.p("Documents/out.txt").exists());
    assert!(sb.p("outside.txt").exists());

    // Explicitly asking the planner about outside files does nothing either.
    let plan = engine.plan_paths(&[sb.p("Documents/out.txt"), sb.p("outside.txt")]);
    assert!(plan.actions.is_empty());
}

#[cfg(unix)]
#[test]
fn symlinks_are_not_followed_out_of_sources() {
    use std::os::unix::fs::symlink;
    let sb = Sandbox::new();
    sb.file("Secret/passwords.txt", "secret");
    sb.file("Secret/linked-file.txt", "secret2");
    symlink(sb.p("Secret"), sb.p("Downloads/link-to-secret")).unwrap();
    symlink(
        sb.p("Secret/linked-file.txt"),
        sb.p("Downloads/file-link.txt"),
    )
    .unwrap();
    let engine = sb.engine(TRASH_ALL_TXT);

    let plan = engine.plan();
    assert!(plan.actions.is_empty(), "{plan:?}");
    // Also when the watcher reports paths through the link.
    let plan = engine.plan_paths(&[
        sb.p("Downloads/link-to-secret/passwords.txt"),
        sb.p("Downloads/file-link.txt"),
    ]);
    assert!(plan.actions.is_empty(), "{plan:?}");
    engine.run(&engine.plan());
    assert!(sb.p("Secret/passwords.txt").exists());
    assert!(sb.p("Secret/linked-file.txt").exists());
    assert!(fs::symlink_metadata(sb.p("Downloads/file-link.txt")).is_ok());
}

#[test]
fn config_and_journal_inside_a_source_are_protected() {
    let sb = Sandbox::new();
    let cfg_path = sb.p("Downloads/neatly.toml");
    let toml = r#"
        [settings]
        journal_dir = "~/Downloads/journal"

        [[rule]]
        name = "Everything"
        sources = ["~/Downloads"]
        recursive = true
        action = "move"
        destination = "~/Elsewhere"
        "#
    .to_string();
    fs::write(&cfg_path, &toml).unwrap();
    sb.file("Downloads/a.txt", "x");

    let mut opts = sb.options();
    opts.journal_dir = None; // use the one from the config
    let engine = Engine::from_file(&cfg_path, opts).unwrap();
    let report = engine.run(&engine.plan());
    assert_eq!(report.done(), 1, "{report:?}");
    assert!(cfg_path.exists(), "config must never be moved");
    let journal = report.journal.unwrap();
    assert!(journal.starts_with(sb.p("Downloads/journal")));

    // A second run must not pick up the journal written by the first one.
    let plan = engine.plan();
    assert!(plan.actions.is_empty(), "{plan:?}");
    engine.undo().unwrap();
    assert!(sb.p("Downloads/a.txt").exists());
}

#[test]
fn home_and_root_sources_are_refused_without_force() {
    let sb = Sandbox::new();
    for src in ["~", if cfg!(windows) { "C:\\\\" } else { "/" }] {
        let toml = format!("[[rule]]\nname = \"x\"\nsources = [\"{src}\"]\naction = \"trash\"\n");
        let cfg = Config::from_toml(&toml, Path::new("t")).unwrap();
        match Engine::new(&cfg, sb.options()) {
            Err(Error::UnsafeSource { .. }) => {}
            Err(e) => panic!("{src}: unexpected error {e}"),
            Ok(_) => panic!("{src}: should have been refused"),
        }
        let mut forced = sb.options();
        forced.force = true;
        assert!(Engine::new(&cfg, forced).is_ok(), "{src} with force");
    }
}

#[test]
fn destination_cannot_overwrite_protected_files() {
    let sb = Sandbox::new();
    let cfg_path = sb.p("Config/neatly.toml");
    fs::create_dir_all(cfg_path.parent().unwrap()).unwrap();
    fs::write(
        &cfg_path,
        r#"
        [[rule]]
        name = "Evil"
        sources = ["~/Downloads"]
        name_glob = "neatly.toml"
        action = "move"
        destination = "~/Config"
        on_conflict = "overwrite"
        "#,
    )
    .unwrap();
    sb.file("Downloads/neatly.toml", "not a config");
    let engine = Engine::from_file(&cfg_path, sb.options()).unwrap();
    let plan = engine.plan();
    assert!(plan.actions.is_empty());
    assert!(
        plan.warnings.iter().any(|w| w.contains("protected")),
        "{plan:?}"
    );
    engine.run(&plan);
    assert!(read(&cfg_path).contains("Evil"));
}
