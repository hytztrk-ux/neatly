//! Tests that run the real `neatly` binary on temporary directories.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

struct Env {
    _tmp: tempfile::TempDir,
    root: PathBuf,
    config: PathBuf,
}

impl Env {
    fn new() -> Env {
        let tmp = tempfile::tempdir().unwrap();
        let root = dunce_like(tmp.path());
        fs::create_dir_all(root.join("in")).unwrap();
        Env {
            config: root.join("neatly.toml"),
            _tmp: tmp,
            root,
        }
    }

    fn cmd(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_neatly"))
            .arg("--config")
            .arg(&self.config)
            .arg("--journal-dir")
            .arg(self.root.join("journal"))
            .arg("--trash-dir")
            .arg(self.root.join("trash"))
            .arg("--no-color")
            .args(args)
            .env_remove("NEATLY_CONFIG")
            .env_remove("NEATLY_JOURNAL_DIR")
            .output()
            .unwrap()
    }

    /// Writes a config; `@IN@` and `@ROOT@` are replaced by TOML literal strings of paths.
    fn write_config(&self, text: &str) {
        let lit = |p: &Path| format!("'{}'", p.display());
        let text = text
            .replace("@IN@", &lit(&self.root.join("in")))
            .replace("@ROOT@", &lit(&self.root));
        fs::write(&self.config, text).unwrap();
    }
}

fn dunce_like(p: &Path) -> PathBuf {
    let c = fs::canonicalize(p).unwrap();
    // Strip the Windows verbatim prefix so paths stay readable and comparable.
    let s = c.to_string_lossy();
    PathBuf::from(s.strip_prefix(r"\\?\").unwrap_or(&s).to_string())
}

fn stdout(o: &Output) -> String {
    String::from_utf8_lossy(&o.stdout).into_owned()
}
fn stderr(o: &Output) -> String {
    String::from_utf8_lossy(&o.stderr).into_owned()
}

const CONFIG: &str = r#"
[[rule]]
name = "Pdfs"
sources = [@IN@]
extensions = ["pdf"]
action = "move"
destination = '@OUT@/{ext}'

[[rule]]
name = "Junk"
sources = [@IN@]
extensions = ["junk"]
action = "trash"
"#;

fn config(env: &Env) -> String {
    let out = format!("{}", env.root.join("out").display());
    CONFIG.replace("@OUT@", &out)
}

#[test]
fn init_writes_example_and_refuses_to_overwrite() {
    let env = Env::new();
    let o = env.cmd(&["init"]);
    assert!(o.status.success(), "{}", stderr(&o));
    assert_eq!(fs::read_to_string(&env.config).unwrap(), neatly_example());
    let o = env.cmd(&["init"]);
    assert_eq!(o.status.code(), Some(2));
    assert!(stderr(&o).contains("--overwrite"));
    assert!(env.cmd(&["init", "--overwrite"]).status.success());
}

fn neatly_example() -> String {
    fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../neatly.example.toml"))
        .unwrap()
}

#[test]
fn missing_and_invalid_config_exit_with_2() {
    let env = Env::new();
    let o = env.cmd(&["plan"]);
    assert_eq!(o.status.code(), Some(2));
    assert!(stderr(&o).contains("neatly init"));

    env.write_config(
        "[[rule]]\nname = \"x\"\nsources = [@IN@]\naction = \"move\"\nolder_than = \"soon\"\n",
    );
    let o = env.cmd(&["validate"]);
    assert_eq!(o.status.code(), Some(2));
    let err = stderr(&o);
    assert!(
        err.contains("destination") && err.contains("older_than"),
        "{err}"
    );
}

#[test]
fn validate_plan_run_undo_round_trip() {
    let env = Env::new();
    env.write_config(&config(&env));
    fs::write(env.root.join("in/report.pdf"), "pdf").unwrap();
    fs::write(env.root.join("in/old.junk"), "junk").unwrap();
    fs::write(env.root.join("in/keep.txt"), "txt").unwrap();

    let o = env.cmd(&["validate"]);
    assert!(o.status.success(), "{}", stderr(&o));
    assert!(stdout(&o).contains("2 rule(s), 2 enabled"));

    let o = env.cmd(&["plan"]);
    assert!(o.status.success());
    let text = stdout(&o);
    assert!(
        text.contains("Pdfs") && text.contains("report.pdf") && text.contains("2 change(s)"),
        "{text}"
    );
    assert!(
        env.root.join("in/report.pdf").exists(),
        "plan must not change anything"
    );

    let o = env.cmd(&["plan", "--json"]);
    let json: serde_json::Value = serde_json::from_slice(&o.stdout).unwrap();
    assert_eq!(json["actions"].as_array().unwrap().len(), 2);

    let o = env.cmd(&["run"]);
    assert!(o.status.success(), "{}{}", stdout(&o), stderr(&o));
    assert!(env.root.join("out/pdf/report.pdf").exists());
    assert!(env.root.join("trash/old.junk").exists());
    assert!(env.root.join("in/keep.txt").exists());

    let o = env.cmd(&["undo", "--json"]);
    assert!(o.status.success());
    let json: serde_json::Value = serde_json::from_slice(&o.stdout).unwrap();
    assert_eq!(json["restored"].as_array().unwrap().len(), 1);
    assert_eq!(json["not_restorable"].as_array().unwrap().len(), 1);
    assert!(env.root.join("in/report.pdf").exists());
    assert!(
        !env.root.join("out").exists(),
        "created folders are removed again"
    );

    let o = env.cmd(&["undo"]);
    assert!(o.status.success());
    assert!(stdout(&o).contains("Nothing to undo"));
}

#[test]
fn run_with_nothing_to_do() {
    let env = Env::new();
    env.write_config(&config(&env));
    let o = env.cmd(&["run"]);
    assert!(o.status.success());
    assert!(stdout(&o).contains("Nothing to do"));
    assert!(!env.root.join("journal").exists());
}
