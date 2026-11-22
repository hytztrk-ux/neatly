//! The watcher organizes files dropped into a watched folder once they settle.

mod common;

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use common::*;
use neatly_core::{WatchEvent, WatchOptions};

fn wait_for(mut cond: impl FnMut() -> bool, timeout: Duration) -> bool {
    let start = Instant::now();
    while start.elapsed() < timeout {
        if cond() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    cond()
}

#[test]
fn watcher_moves_new_files_and_ignores_partial_downloads() {
    let sb = Sandbox::new();
    let engine = sb.engine(
        r#"
        [[rule]]
        name = "Pdfs"
        sources = ["~/Downloads"]
        extensions = ["pdf"]
        action = "move"
        destination = "~/Documents/PDF"

        [[rule]]
        name = "Everything else"
        sources = ["~/Downloads"]
        action = "move"
        destination = "~/Other"
        "#,
    );
    // A file that exists before watching starts is left alone.
    sb.file("Downloads/existing.pdf", "old");

    let stop = Arc::new(AtomicBool::new(false));
    let started = Arc::new(AtomicBool::new(false));
    let runs = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let handle = {
        let stop = stop.clone();
        let started = started.clone();
        let runs = runs.clone();
        std::thread::spawn(move || {
            let opts = WatchOptions {
                settle: Duration::from_millis(400),
                tick: Duration::from_millis(50),
            };
            engine
                .watch(&opts, &stop, &mut |ev| match ev {
                    WatchEvent::Started { .. } => started.store(true, Ordering::SeqCst),
                    WatchEvent::Ran { .. } => {
                        runs.fetch_add(1, Ordering::SeqCst);
                    }
                    WatchEvent::Warning(_) => {}
                })
                .unwrap();
            engine
        })
    };
    assert!(wait_for(
        || started.load(Ordering::SeqCst),
        Duration::from_secs(10)
    ));
    // Give the OS watcher a moment to be fully registered.
    std::thread::sleep(Duration::from_millis(200));

    sb.file("Downloads/new.pdf", "fresh");
    sb.file("Downloads/movie.mkv.part", "half");

    let moved = wait_for(
        || sb.p("Documents/PDF/new.pdf").exists(),
        Duration::from_secs(15),
    );
    // Let a few more ticks pass so a wrongly-handled .part file would have been moved too.
    std::thread::sleep(Duration::from_millis(1200));
    stop.store(true, Ordering::SeqCst);
    let engine = handle.join().unwrap();

    assert!(moved, "new.pdf was not moved by the watcher");
    assert!(!sb.p("Downloads/new.pdf").exists());
    assert!(
        sb.p("Downloads/movie.mkv.part").exists(),
        "partial download must be left alone"
    );
    assert!(
        sb.p("Downloads/existing.pdf").exists(),
        "pre-existing files are not touched by watch"
    );
    assert!(runs.load(Ordering::SeqCst) >= 1);

    // Watch runs are journaled and undoable like any other run.
    let undo = engine.undo().unwrap();
    assert_eq!(undo.restored.len(), 1);
    assert!(sb.p("Downloads/new.pdf").exists());
}
