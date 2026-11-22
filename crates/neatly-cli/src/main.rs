//! `neatly`: a safe, rule-based file organizer.

mod output;

use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use clap::{Parser, Subcommand};
use neatly_core::{
    Config, EXAMPLE_CONFIG, Engine, EngineOptions, Error, FolderTrash, SystemTrash, TrashBackend,
    WatchEvent, WatchOptions, default_config_path,
};

use output::{Printer, Style};

/// Exit code: everything went fine.
const EXIT_OK: u8 = 0;
/// Exit code: some operations failed, or a runtime error occurred.
const EXIT_FAILURE: u8 = 1;
/// Exit code: invalid configuration or usage.
const EXIT_CONFIG: u8 = 2;

const AFTER_HELP: &str = "\
Typical use:
  neatly init        write an example config and edit it
  neatly validate    check the config
  neatly plan        see what would happen (changes nothing)
  neatly run         apply the rules (journaled)
  neatly undo        reverse the last run
  neatly watch       keep tidying new files as they arrive

Exit codes: 0 success, 1 some operations failed or runtime error, 2 invalid config or usage.";

/// Tidy folders such as Downloads and Desktop with rules you write. Safe by default:
/// preview first, everything undoable.
#[derive(Parser, Debug)]
#[command(name = "neatly", version, about, long_about = None, after_help = AFTER_HELP)]
struct Cli {
    /// Config file [default: the platform config folder, e.g. ~/.config/neatly/neatly.toml]
    #[arg(short, long, global = true, env = "NEATLY_CONFIG", value_name = "FILE")]
    config: Option<PathBuf>,

    /// Folder for undo journals (overrides `journal_dir` in the config)
    #[arg(long, global = true, env = "NEATLY_JOURNAL_DIR", value_name = "DIR")]
    journal_dir: Option<PathBuf>,

    /// Allow a filesystem root or your home folder itself as a source folder
    #[arg(long, global = true)]
    force: bool,

    /// Disable colored output (also honors the NO_COLOR environment variable)
    #[arg(long, global = true)]
    no_color: bool,

    /// Move "trashed" files into this folder instead of the system trash (for testing)
    #[arg(
        long,
        global = true,
        env = "NEATLY_TRASH_DIR",
        value_name = "DIR",
        hide = true
    )]
    trash_dir: Option<PathBuf>,

    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand, Debug)]
enum Command {
    /// Write a commented example config file
    Init {
        /// Replace an existing config file
        #[arg(long)]
        overwrite: bool,
    },
    /// Check the config file for mistakes
    Validate,
    /// Show what `run` would do, without changing anything
    Plan {
        /// Print the plan as JSON
        #[arg(long)]
        json: bool,
    },
    /// Apply the rules now (every change is journaled for `undo`)
    Run {
        /// Print the result as JSON
        #[arg(long)]
        json: bool,
    },
    /// Reverse the most recent run
    Undo {
        /// Print the result as JSON
        #[arg(long)]
        json: bool,
    },
    /// Watch the source folders and tidy new files as they arrive (Ctrl+C to stop)
    Watch {
        /// Seconds a new file must stay unchanged before it is handled
        /// [default: settings.settle_seconds, or 3]
        #[arg(long, value_name = "SECONDS")]
        settle: Option<f64>,
    },
}

/// An error with the exit code it maps to.
struct Failure {
    code: u8,
    message: String,
}

impl From<Error> for Failure {
    fn from(e: Error) -> Self {
        let code = if e.is_config_error() {
            EXIT_CONFIG
        } else {
            EXIT_FAILURE
        };
        Failure {
            code,
            message: e.to_string(),
        }
    }
}

impl From<anyhow::Error> for Failure {
    fn from(e: anyhow::Error) -> Self {
        Failure {
            code: EXIT_FAILURE,
            message: format!("{e:#}"),
        }
    }
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    let style = Style::detect(cli.no_color);
    match run(cli, style) {
        Ok(code) => ExitCode::from(code),
        Err(f) => {
            eprintln!("{} {}", style.red("error:"), f.message);
            ExitCode::from(f.code)
        }
    }
}

fn config_path(cli: &Cli) -> Result<PathBuf, Failure> {
    cli.config
        .clone()
        .or_else(default_config_path)
        .ok_or(Failure {
            code: EXIT_CONFIG,
            message: "cannot determine a default config location; pass --config FILE".into(),
        })
}

fn engine(cli: &Cli, path: &Path) -> Result<Engine, Failure> {
    if !path.exists() {
        return Err(Failure {
            code: EXIT_CONFIG,
            message: format!(
                "no config file at {}. Create one with `neatly init`, or pass --config FILE.",
                path.display()
            ),
        });
    }
    let trash: Arc<dyn TrashBackend> = match &cli.trash_dir {
        Some(d) => Arc::new(FolderTrash::new(d)),
        None => Arc::new(SystemTrash),
    };
    let opts = EngineOptions {
        journal_dir: cli.journal_dir.clone(),
        force: cli.force,
        trash,
        ..EngineOptions::default()
    };
    Ok(Engine::from_file(path, opts)?)
}

fn print_json<T: serde::Serialize>(value: &T) -> Result<(), Failure> {
    let s = serde_json::to_string_pretty(value).map_err(|e| Failure {
        code: EXIT_FAILURE,
        message: e.to_string(),
    })?;
    println!("{s}");
    Ok(())
}

fn run(cli: Cli, style: Style) -> Result<u8, Failure> {
    let path = config_path(&cli)?;
    match &cli.command {
        Command::Init { overwrite } => {
            if path.exists() && !overwrite {
                return Err(Failure {
                    code: EXIT_CONFIG,
                    message: format!(
                        "{} already exists; pass --overwrite to replace it",
                        path.display()
                    ),
                });
            }
            if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
                std::fs::create_dir_all(parent).map_err(|e| {
                    Failure::from(anyhow::anyhow!("cannot create {}: {e}", parent.display()))
                })?;
            }
            std::fs::write(&path, EXAMPLE_CONFIG).map_err(|e| {
                Failure::from(anyhow::anyhow!("cannot write {}: {e}", path.display()))
            })?;
            println!("{} {}", style.green("Wrote"), path.display());
            println!("Edit it, then run `neatly plan` to preview what would happen.");
            Ok(EXIT_OK)
        }
        Command::Validate => {
            let engine = engine(&cli, &path)?;
            let printer = Printer {
                style,
                home: engine.home_dir(),
            };
            let compiled = engine.compiled();
            let total = Config::load(&path).map(|c| c.rules.len()).unwrap_or(0);
            println!(
                "{} {} is valid: {} rule(s), {} enabled.",
                style.green("ok:"),
                printer.path(&path),
                total,
                compiled.rules.len()
            );
            for r in &compiled.rules {
                let sources: Vec<String> =
                    r.sources.iter().map(|s| printer.path(&s.path)).collect();
                println!(
                    "  {} {} {}",
                    style.bold(&r.name),
                    style.dim(&format!("[{}]", r.action)),
                    style.dim(&sources.join(", "))
                );
            }
            println!("Undo journals: {}", printer.path(engine.journal_dir()));
            printer.warnings(
                &compiled
                    .warnings
                    .iter()
                    .map(|w| w.to_string())
                    .collect::<Vec<_>>(),
            );
            Ok(EXIT_OK)
        }
        Command::Plan { json } => {
            let engine = engine(&cli, &path)?;
            let plan = engine.plan();
            if *json {
                print_json(&plan)?;
            } else {
                Printer {
                    style,
                    home: engine.home_dir(),
                }
                .plan(&plan, &path);
            }
            Ok(EXIT_OK)
        }
        Command::Run { json } => {
            let engine = engine(&cli, &path)?;
            let plan = engine.plan();
            let printer = Printer {
                style,
                home: engine.home_dir(),
            };
            if plan.is_empty() {
                if *json {
                    print_json(&engine.run(&plan))?;
                } else {
                    println!("Nothing to do: no file matches any rule.");
                    printer.warnings(&plan.warnings);
                }
                return Ok(EXIT_OK);
            }
            let report = engine.run(&plan);
            if *json {
                print_json(&report)?;
            } else {
                printer.report(&report);
                printer.warnings(&plan.warnings);
            }
            Ok(if report.failed() > 0 {
                EXIT_FAILURE
            } else {
                EXIT_OK
            })
        }
        Command::Undo { json } => {
            let engine = engine(&cli, &path)?;
            match engine.undo() {
                Ok(report) => {
                    if *json {
                        print_json(&report)?;
                    } else {
                        Printer {
                            style,
                            home: engine.home_dir(),
                        }
                        .undo(&report);
                    }
                    Ok(if report.failed.is_empty() {
                        EXIT_OK
                    } else {
                        EXIT_FAILURE
                    })
                }
                Err(Error::NothingToUndo(dir)) => {
                    if *json {
                        println!("null");
                    } else {
                        println!(
                            "Nothing to undo (no journal of a previous run in {}).",
                            dir.display()
                        );
                    }
                    Ok(EXIT_OK)
                }
                Err(e) => Err(e.into()),
            }
        }
        Command::Watch { settle } => {
            let engine = engine(&cli, &path)?;
            let printer = Printer {
                style,
                home: engine.home_dir(),
            };
            let settle = match settle {
                Some(s) if s.is_finite() && *s >= 0.0 => Duration::from_secs_f64(*s),
                Some(_) => {
                    return Err(Failure {
                        code: EXIT_CONFIG,
                        message: "--settle must be a positive number of seconds".into(),
                    });
                }
                None => Duration::from_secs(engine.compiled().settings.settle_seconds),
            };
            let opts = WatchOptions {
                settle,
                ..WatchOptions::default()
            };
            // Stop cleanly on Ctrl+C / SIGTERM: the current batch finishes and is journaled.
            let stop = Arc::new(AtomicBool::new(false));
            {
                let stop = stop.clone();
                ctrlc::set_handler(move || stop.store(true, Ordering::SeqCst)).map_err(|e| {
                    Failure::from(anyhow::anyhow!("cannot install Ctrl+C handler: {e}"))
                })?;
            }
            let mut failures = 0usize;
            engine.watch(&opts, &stop, &mut |event| match event {
                WatchEvent::Started { folders } => {
                    println!("{}", style.bold("Watching (Ctrl+C to stop):"));
                    for (f, recursive) in folders {
                        let suffix = if recursive { " (with sub-folders)" } else { "" };
                        println!("  {}{}", printer.path(&f), style.dim(suffix));
                    }
                    println!(
                        "{}",
                        style.dim(&format!(
                            "New files are handled after {:.1}s without changes.",
                            settle.as_secs_f64()
                        ))
                    );
                }
                WatchEvent::Ran { report, .. } => {
                    let now = chrono::Local::now().format("%H:%M:%S").to_string();
                    for r in &report.results {
                        if r.action.action == neatly_core::ActionKind::Skip {
                            continue;
                        }
                        let lines = printer.result_line(r);
                        for (i, l) in lines.iter().enumerate() {
                            if i == 0 {
                                println!(
                                    "{} [{}] {}",
                                    style.dim(&now),
                                    r.action.rule,
                                    l.trim_start()
                                );
                            } else {
                                println!("{}", l);
                            }
                        }
                    }
                    failures += report.failed();
                }
                WatchEvent::Warning(w) => println!("{} {w}", style.yellow("warning:")),
            })?;
            println!("Stopped watching.");
            Ok(if failures > 0 { EXIT_FAILURE } else { EXIT_OK })
        }
    }
}
