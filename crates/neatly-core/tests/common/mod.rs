#![allow(dead_code)]

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use neatly_core::{Config, Engine, EngineOptions, Environment, FolderTrash};

/// A fake environment whose home directory lives inside a temp dir.
pub struct TestEnv {
    pub home: PathBuf,
}

impl Environment for TestEnv {
    fn home_dir(&self) -> Option<PathBuf> {
        Some(self.home.clone())
    }
    fn var(&self, name: &str) -> Option<String> {
        match name {
            "NEATLY_TEST_DATA" => Some(self.home.join("data").to_string_lossy().into_owned()),
            _ => None,
        }
    }
}

/// A temporary sandbox with a fake home, Downloads/Desktop folders, a journal folder and
/// a folder-backed trash.
pub struct Sandbox {
    _tmp: tempfile::TempDir,
    pub root: PathBuf,
    pub home: PathBuf,
    pub downloads: PathBuf,
    pub desktop: PathBuf,
    pub journal: PathBuf,
    pub trash_dir: PathBuf,
    pub trash: Arc<FolderTrash>,
}

impl Sandbox {
    pub fn new() -> Sandbox {
        let tmp = tempfile::tempdir().unwrap();
        let root = dunce::canonicalize(tmp.path()).unwrap();
        let home = root.join("home");
        let downloads = home.join("Downloads");
        let desktop = home.join("Desktop");
        fs::create_dir_all(&downloads).unwrap();
        fs::create_dir_all(&desktop).unwrap();
        let trash_dir = root.join("trash");
        Sandbox {
            _tmp: tmp,
            journal: root.join("journal"),
            trash: Arc::new(FolderTrash::new(&trash_dir)),
            trash_dir,
            root,
            home,
            downloads,
            desktop,
        }
    }

    pub fn options(&self) -> EngineOptions {
        EngineOptions {
            config_path: None,
            journal_dir: Some(self.journal.clone()),
            force: false,
            env: Arc::new(TestEnv {
                home: self.home.clone(),
            }),
            trash: self.trash.clone(),
        }
    }

    pub fn engine(&self, toml: &str) -> Engine {
        self.try_engine(toml).unwrap()
    }

    pub fn try_engine(&self, toml: &str) -> neatly_core::Result<Engine> {
        let cfg = Config::from_toml(toml, Path::new("test.toml"))?;
        Engine::new(&cfg, self.options())
    }

    /// Writes a file (creating parents) and returns its path.
    pub fn file(&self, rel: &str, contents: &str) -> PathBuf {
        let p = self.home.join(rel);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(&p, contents).unwrap();
        p
    }

    /// Writes a file with a modification time `age` in the past.
    pub fn old_file(&self, rel: &str, contents: &str, age: Duration) -> PathBuf {
        let p = self.file(rel, contents);
        set_mtime(&p, SystemTime::now() - age);
        p
    }

    pub fn p(&self, rel: &str) -> PathBuf {
        self.home.join(rel)
    }

    /// Sorted list of all files below the sandbox root (relative), for comparisons.
    pub fn snapshot(&self) -> Vec<String> {
        let mut v: Vec<String> = walkdir::WalkDir::new(&self.root)
            .into_iter()
            .flatten()
            .map(|e| {
                e.path()
                    .strip_prefix(&self.root)
                    .unwrap()
                    .to_string_lossy()
                    .replace('\\', "/")
            })
            .collect();
        v.sort();
        v
    }
}

pub fn set_mtime(p: &Path, t: SystemTime) {
    let f = fs::OpenOptions::new().write(true).open(p).unwrap();
    f.set_modified(t).unwrap();
}

pub const DAY: Duration = Duration::from_secs(86_400);

pub fn read(p: &Path) -> String {
    fs::read_to_string(p).unwrap()
}
