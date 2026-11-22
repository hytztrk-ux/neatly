//! End-to-end tests of planning, running and undoing on temporary directories.

mod common;

use std::fs;

use chrono::{DateTime, Datelike, Local};
use common::*;
use neatly_core::{ActionKind, Error, Outcome, PlanNote};

#[test]
fn plan_changes_nothing() {
    let sb = Sandbox::new();
    sb.file("Downloads/fatura-mart.pdf", "x");
    sb.file("Downloads/setup.exe", "x");
    let engine = sb.engine(
        r#"
        [[rule]]
        name = "Invoices"
        sources = ["~/Downloads"]
        name_glob = "*fatura*"
        action = "move"
        destination = "~/Documents/Invoices/{year}"

        [[rule]]
        name = "Installers"
        sources = ["~/Downloads"]
        kinds = ["installers"]
        action = "trash"
        "#,
    );
    let before = sb.snapshot();
    let plan = engine.plan();
    assert_eq!(plan.actions.len(), 2);
    assert_eq!(sb.snapshot(), before, "planning must not touch the disk");
    assert!(!sb.journal.exists());
}

#[test]
fn run_moves_files_using_templates_and_writes_journal() {
    let sb = Sandbox::new();
    let inv = sb.file("Downloads/Fatura Mart.PDF", "invoice");
    let shot = sb.file("Desktop/Screenshot 2026-05-01.png", "png");
    let mtime: DateTime<Local> = fs::metadata(&shot).unwrap().modified().unwrap().into();
    let engine = sb.engine(
        r#"
        [[rule]]
        name = "Invoices"
        sources = ["~/Downloads"]
        extensions = ["pdf"]
        name_regex = "(?i)fatura"
        action = "move"
        destination = "~/Documents/Invoices/{year}"

        [[rule]]
        name = "Screenshots"
        sources = ["~/Desktop"]
        kinds = ["images"]
        action = "move"
        destination = "~/Pictures/Screenshots/{year}-{month}"
        rename_to = "{date}_{name}.{ext}"
        "#,
    );
    let plan = engine.plan();
    assert_eq!(plan.change_count(), 2);
    let report = engine.run(&plan);
    assert_eq!(report.failed(), 0, "{report:?}");
    assert_eq!(report.done(), 2);

    let year = mtime.year();
    let inv_dest = sb.p(&format!("Documents/Invoices/{year}/Fatura Mart.PDF"));
    assert!(!inv.exists());
    assert_eq!(read(&inv_dest), "invoice");

    let shot_dest = sb.p(&format!(
        "Pictures/Screenshots/{year}-{:02}/{year}-{:02}-{:02}_Screenshot 2026-05-01.png",
        mtime.month(),
        mtime.month(),
        mtime.day()
    ));
    assert!(!shot.exists());
    assert_eq!(read(&shot_dest), "png");

    let journal = report.journal.expect("journal written");
    assert!(journal.starts_with(&sb.journal));
    let text = read(&journal);
    assert!(text.contains("\"op\":\"moved\""));
    assert!(text.contains("\"op\":\"created_dir\""));
}

#[test]
fn first_matching_rule_wins_and_skip_protects() {
    let sb = Sandbox::new();
    sb.file("Downloads/keep-this-setup.exe", "x");
    sb.file("Downloads/setup.exe", "x");
    let engine = sb.engine(
        r#"
        [[rule]]
        name = "Keep"
        sources = ["~/Downloads"]
        name_glob = "keep*"
        action = "skip"

        [[rule]]
        name = "Installers A"
        sources = ["~/Downloads"]
        kinds = ["installers"]
        action = "move"
        destination = "~/A"

        [[rule]]
        name = "Installers B"
        sources = ["~/Downloads"]
        kinds = ["installers"]
        action = "move"
        destination = "~/B"
        "#,
    );
    let plan = engine.plan();
    assert_eq!(plan.actions.len(), 2);
    assert_eq!(plan.actions[0].rule, "Keep");
    assert_eq!(plan.actions[0].action, ActionKind::Skip);
    assert_eq!(plan.actions[1].rule, "Installers A");
    let report = engine.run(&plan);
    assert_eq!(report.failed(), 0);
    assert!(sb.p("Downloads/keep-this-setup.exe").exists());
    assert!(sb.p("A/setup.exe").exists());
    assert!(!sb.p("B").exists());
}

const MOVE_TO_DOCS: &str = r#"
[[rule]]
name = "Docs"
sources = ["~/Downloads", "~/Desktop"]
extensions = ["txt"]
action = "move"
destination = "~/Docs"
on_conflict = "POLICY"
"#;

#[test]
fn conflict_rename_adds_numeric_suffix_for_disk_and_in_plan_collisions() {
    let sb = Sandbox::new();
    sb.file("Docs/a.txt", "existing");
    sb.file("Downloads/a.txt", "from downloads");
    sb.file("Desktop/a.txt", "from desktop");
    let engine = sb.engine(&MOVE_TO_DOCS.replace("POLICY", "rename"));
    let plan = engine.plan();
    assert_eq!(plan.actions.len(), 2);
    for a in &plan.actions {
        assert!(
            matches!(a.note, Some(PlanNote::RenamedToAvoidConflict { .. })),
            "{a:?}"
        );
    }
    let report = engine.run(&plan);
    assert_eq!(report.failed(), 0);
    assert_eq!(read(&sb.p("Docs/a.txt")), "existing");
    let mut got = vec![read(&sb.p("Docs/a (1).txt")), read(&sb.p("Docs/a (2).txt"))];
    got.sort();
    assert_eq!(got, vec!["from desktop", "from downloads"]);
}

#[test]
fn conflict_skip_leaves_source_in_place() {
    let sb = Sandbox::new();
    sb.file("Docs/a.txt", "existing");
    sb.file("Downloads/a.txt", "new");
    let engine = sb.engine(&MOVE_TO_DOCS.replace("POLICY", "skip"));
    let plan = engine.plan();
    assert_eq!(plan.actions.len(), 1);
    assert_eq!(plan.actions[0].action, ActionKind::Skip);
    assert_eq!(plan.actions[0].note, Some(PlanNote::DestinationExists));
    assert!(plan.is_empty());
    let report = engine.run(&plan);
    assert_eq!(report.failed(), 0);
    assert_eq!(read(&sb.p("Docs/a.txt")), "existing");
    assert_eq!(read(&sb.p("Downloads/a.txt")), "new");
    assert!(report.journal.is_none(), "nothing changed, so no journal");
}

#[test]
fn conflict_skip_is_rechecked_at_execution_time() {
    let sb = Sandbox::new();
    sb.file("Downloads/a.txt", "new");
    let engine = sb.engine(&MOVE_TO_DOCS.replace("POLICY", "skip"));
    let plan = engine.plan();
    assert_eq!(plan.actions[0].action, ActionKind::Move);
    // Someone creates the destination between plan and run.
    sb.file("Docs/a.txt", "sneaky");
    let report = engine.run(&plan);
    assert!(matches!(report.results[0].outcome, Outcome::Skipped { .. }));
    assert_eq!(read(&sb.p("Docs/a.txt")), "sneaky");
    assert_eq!(read(&sb.p("Downloads/a.txt")), "new");
}

#[test]
fn conflict_overwrite_sends_existing_file_to_trash() {
    let sb = Sandbox::new();
    sb.file("Docs/a.txt", "old version");
    sb.file("Downloads/a.txt", "new version");
    let engine = sb.engine(&MOVE_TO_DOCS.replace("POLICY", "overwrite"));
    let plan = engine.plan();
    assert_eq!(plan.actions[0].note, Some(PlanNote::WillReplaceExisting));
    let report = engine.run(&plan);
    assert_eq!(report.failed(), 0);
    assert!(matches!(
        report.results[0].outcome,
        Outcome::Done {
            replaced_existing: true,
            ..
        }
    ));
    assert_eq!(read(&sb.p("Docs/a.txt")), "new version");
    let trashed = sb.trash.items();
    assert_eq!(trashed.len(), 1);
    assert_eq!(read(&trashed[0].1), "old version");

    let undo = engine.undo().unwrap();
    assert_eq!(undo.restored.len(), 1);
    assert_eq!(read(&sb.p("Downloads/a.txt")), "new version");
    assert_eq!(
        undo.not_restorable.len(),
        1,
        "the replaced file stays in the trash"
    );
}

#[test]
fn undo_reverses_moves_renames_copies_and_created_folders() {
    let sb = Sandbox::new();
    sb.file("Downloads/report.pdf", "pdf");
    sb.file("Downloads/song.mp3", "mp3");
    sb.file("Desktop/scan1.pdf", "scan");
    let engine = sb.engine(
        r#"
        [[rule]]
        name = "Docs"
        sources = ["~/Downloads"]
        kinds = ["documents"]
        action = "move"
        destination = "~/Documents/{kind}/{year}"

        [[rule]]
        name = "Music backup"
        sources = ["~/Downloads"]
        kinds = ["audio"]
        action = "copy"
        destination = "~/Backup/Music"

        [[rule]]
        name = "Scans"
        sources = ["~/Desktop"]
        name_glob = "scan*"
        action = "rename"
        rename_to = "scanned-{name}.{ext}"
        "#,
    );
    let before = sb.snapshot();
    let report = engine.run(&engine.plan());
    assert_eq!(report.done(), 3, "{report:?}");
    assert!(sb.p("Backup/Music/song.mp3").exists());
    assert!(sb.p("Downloads/song.mp3").exists());
    assert!(sb.p("Desktop/scanned-scan1.pdf").exists());
    assert!(!sb.p("Downloads/report.pdf").exists());

    let undo = engine.undo().unwrap();
    assert_eq!(undo.restored.len(), 2);
    assert_eq!(undo.removed_copies.len(), 1);
    assert!(undo.failed.is_empty(), "{undo:?}");
    // Folders created by the run (Documents, Documents/documents, .../year, Backup, Backup/Music) are gone.
    assert_eq!(undo.removed_dirs.len(), 5, "{undo:?}");

    let mut after = sb.snapshot();
    after.retain(|p| !p.starts_with("journal"));
    let mut expected = before.clone();
    expected.retain(|p| !p.starts_with("journal"));
    assert_eq!(after, expected, "undo restores the original tree");

    // The journal is marked as undone; there is nothing left to undo.
    assert!(undo.journal.to_string_lossy().ends_with(".undone.jsonl"));
    assert!(matches!(engine.undo(), Err(Error::NothingToUndo(_))));
}

#[test]
fn undo_only_reverses_the_last_run() {
    let sb = Sandbox::new();
    let toml = r#"
        [[rule]]
        name = "Txt"
        sources = ["~/Downloads"]
        extensions = ["txt"]
        action = "move"
        destination = "~/Txt"
    "#;
    let engine = sb.engine(toml);
    sb.file("Downloads/one.txt", "1");
    engine.run(&engine.plan());
    // Make sure the second journal gets a later name.
    std::thread::sleep(std::time::Duration::from_millis(5));
    sb.file("Downloads/two.txt", "2");
    engine.run(&engine.plan());

    engine.undo().unwrap();
    assert!(sb.p("Txt/one.txt").exists());
    assert!(sb.p("Downloads/two.txt").exists());
    engine.undo().unwrap();
    assert!(sb.p("Downloads/one.txt").exists());
}

#[test]
fn undo_does_not_clobber_a_reoccupied_path() {
    let sb = Sandbox::new();
    let engine = sb.engine(
        r#"
        [[rule]]
        name = "Txt"
        sources = ["~/Downloads"]
        extensions = ["txt"]
        action = "move"
        destination = "~/Txt"
        "#,
    );
    sb.file("Downloads/a.txt", "original");
    engine.run(&engine.plan());
    sb.file("Downloads/a.txt", "newer file with same name");
    let undo = engine.undo().unwrap();
    assert_eq!(undo.failed.len(), 1);
    assert_eq!(read(&sb.p("Downloads/a.txt")), "newer file with same name");
    assert_eq!(read(&sb.p("Txt/a.txt")), "original");
}

#[test]
fn trash_uses_the_backend_and_is_reported_as_not_restorable() {
    let sb = Sandbox::new();
    sb.old_file("Downloads/old-setup.msi", "x", DAY * 40);
    sb.old_file("Downloads/new-setup.msi", "x", DAY * 2);
    let engine = sb.engine(
        r#"
        [[rule]]
        name = "Old installers"
        sources = ["~/Downloads"]
        kinds = ["installers"]
        older_than = "30d"
        action = "trash"
        "#,
    );
    let plan = engine.plan();
    assert_eq!(plan.actions.len(), 1);
    assert!(plan.actions[0].source.ends_with("old-setup.msi"));
    let report = engine.run(&plan);
    assert_eq!(report.done(), 1);
    assert!(!sb.p("Downloads/old-setup.msi").exists());
    assert!(sb.p("Downloads/new-setup.msi").exists());
    assert!(sb.trash_dir.join("old-setup.msi").exists());

    let undo = engine.undo().unwrap();
    assert_eq!(undo.not_restorable.len(), 1);
    assert!(undo.restored.is_empty());
}

#[test]
fn delete_needs_explicit_permission() {
    let sb = Sandbox::new();
    sb.file("Downloads/x.tmpfile", "x");
    let without = r#"
        [[rule]]
        name = "Nuke"
        sources = ["~/Downloads"]
        extensions = ["tmpfile"]
        action = "delete"
    "#;
    match sb.try_engine(without) {
        Err(Error::Invalid(issues)) => assert!(issues.iter().any(|i| i.field == "allow_delete")),
        other => panic!("expected validation error, got {:?}", other.err()),
    }
    let engine = sb.engine(&format!("{without}allow_delete = true\n"));
    let report = engine.run(&engine.plan());
    assert_eq!(report.done(), 1);
    assert!(!sb.p("Downloads/x.tmpfile").exists());
    assert!(sb.trash.items().is_empty(), "delete bypasses the trash");
    let undo = engine.undo().unwrap();
    assert_eq!(undo.not_restorable.len(), 1);
}

#[test]
fn recursion_and_max_depth() {
    let sb = Sandbox::new();
    sb.file("Downloads/a.txt", "1");
    sb.file("Downloads/l2/b.txt", "2");
    sb.file("Downloads/l2/l3/c.txt", "3");
    let flat = sb.engine(
        r#"
        [[rule]]
        name = "T"
        sources = ["~/Downloads"]
        extensions = ["txt"]
        action = "trash"
        "#,
    );
    assert_eq!(flat.plan().actions.len(), 1);
    let depth2 = sb.engine(
        r#"
        [[rule]]
        name = "T"
        sources = ["~/Downloads"]
        recursive = true
        max_depth = 2
        extensions = ["txt"]
        action = "trash"
        "#,
    );
    assert_eq!(depth2.plan().actions.len(), 2);
    let all = sb.engine(
        r#"
        [[rule]]
        name = "T"
        sources = ["~/Downloads"]
        recursive = true
        extensions = ["txt"]
        action = "trash"
        "#,
    );
    assert_eq!(all.plan().actions.len(), 3);
}

#[test]
fn relative_destination_is_inside_the_source_and_reruns_are_stable() {
    let sb = Sandbox::new();
    sb.file("Downloads/photo.jpg", "j");
    sb.file("Downloads/notes.pdf", "p");
    let engine = sb.engine(
        r#"
        [[rule]]
        name = "By kind"
        sources = ["~/Downloads"]
        recursive = true
        kinds = ["images", "documents"]
        action = "move"
        destination = "Sorted/{kind}"
        "#,
    );
    let report = engine.run(&engine.plan());
    assert_eq!(report.done(), 2);
    assert!(sb.p("Downloads/Sorted/images/photo.jpg").exists());
    assert!(sb.p("Downloads/Sorted/documents/notes.pdf").exists());
    // Second run: files are already where they belong, nothing to do.
    let again = engine.plan();
    assert!(again.actions.is_empty(), "{again:?}");
}

#[test]
fn temp_hidden_and_system_files_are_ignored() {
    let sb = Sandbox::new();
    for f in [
        "Downloads/movie.mp4.crdownload",
        "Downloads/file.part",
        "Downloads/x.tmp",
        "Downloads/.hidden.txt",
        "Downloads/desktop.ini",
        "Downloads/~$report.docx",
        "Downloads/real.txt",
    ] {
        sb.file(f, "x");
    }
    let engine = sb.engine(
        r#"
        [[rule]]
        name = "Everything"
        sources = ["~/Downloads"]
        action = "trash"
        "#,
    );
    let plan = engine.plan();
    let names: Vec<_> = plan
        .actions
        .iter()
        .map(|a| a.source.file_name().unwrap().to_string_lossy().into_owned())
        .collect();
    assert_eq!(names, vec!["real.txt"]);
}

#[test]
fn environment_variables_in_paths() {
    let sb = Sandbox::new();
    fs::create_dir_all(sb.p("data/in")).unwrap();
    sb.file("data/in/a.txt", "x");
    let engine = sb.engine(
        r#"
        [[rule]]
        name = "Env"
        sources = ["${NEATLY_TEST_DATA}/in"]
        action = "move"
        destination = "$NEATLY_TEST_DATA/out/{ext}"
        "#,
    );
    let report = engine.run(&engine.plan());
    assert_eq!(report.done(), 1);
    assert!(sb.p("data/out/txt/a.txt").exists());
}

#[test]
fn plan_serializes_to_json() {
    let sb = Sandbox::new();
    sb.file("Downloads/a.zip", "x");
    let engine = sb.engine(
        r#"
        [[rule]]
        name = "Zips"
        sources = ["~/Downloads"]
        kinds = ["archives"]
        action = "move"
        destination = "~/Archives"
        "#,
    );
    let json = serde_json::to_value(engine.plan()).unwrap();
    assert_eq!(json["actions"][0]["action"], "move");
    assert_eq!(json["actions"][0]["rule"], "Zips");
    assert!(
        json["actions"][0]["destination"]
            .as_str()
            .unwrap()
            .ends_with("a.zip")
    );
}
