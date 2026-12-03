<p align="center">
  <img src="assets/banner.svg" alt="neatly: rule-based file organizer. Preview first, undo anything, one binary." width="860">
</p>

<p align="center">
  You write a few rules in a TOML file; neatly shows you what it would move, does it when
  you say so, and can put everything back.
</p>

<p align="center">
  <a href="https://github.com/hytztrk-ux/neatly/actions/workflows/ci.yml"><img src="https://github.com/hytztrk-ux/neatly/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-blue.svg" alt="License: MIT"></a>
  <img src="https://img.shields.io/badge/rust-1.95%2B-orange.svg" alt="Rust 1.95+">
  <img src="https://img.shields.io/badge/platform-Linux%20%7C%20macOS%20%7C%20Windows-lightgrey.svg" alt="Platforms: Linux, macOS, Windows">
</p>

<p align="center"><b>English</b> · <a href="README.tr.md">Türkçe</a> · <a href="README.zh-CN.md">简体中文</a></p>

---

A messy Downloads folder, the plan for it, and nothing touched yet:

<p align="center"><img src="assets/cli-plan.svg" alt="neatly plan output for a sample Downloads and Desktop folder" width="780"></p>

`neatly run` applies that plan. The same two folders before and after:

<p align="center"><img src="assets/before-after.svg" alt="Folder tree before and after neatly run" width="780"></p>

The `.part` file is a download in progress and is ignored; `keep-passport-scan.pdf` is
protected by a `skip` rule; the 41-day-old installer went to the trash; the `.deb` is only
five days old, so no rule matched it.

There is also a desktop app for people who would rather not edit TOML. It uses the same
library as the command line:

<p align="center"><img src="assets/gui-preview.png" alt="neatly-gui showing the preview of a plan" width="860"></p>

All of the above was captured from the release build running against a throwaway home
folder. The run and undo output is further down, in [Undo](#undo).

## Quick start

Prebuilt binaries for Linux, macOS and Windows are on the [Releases page](https://github.com/hytztrk-ux/neatly/releases). Building from source needs Rust 1.95 or newer:

```sh
git clone https://github.com/hytztrk-ux/neatly
cd neatly
cargo build --release
# target/release/neatly and target/release/neatly-gui
```

Only the command line tool:
`cargo install --git https://github.com/hytztrk-ux/neatly neatly-cli`.

Then:

```sh
neatly init        # writes a commented example config and prints where
neatly validate    # checks it
neatly plan        # shows what would happen; changes nothing
neatly run         # does it, and writes an undo journal
neatly undo        # puts everything from the last run back
```

The example config from `neatly init` is the one used in the screenshots above. Edit it,
run `neatly plan` again, and repeat until the plan looks right.

| System  | Config file                                        | Undo journals                                   |
|---------|----------------------------------------------------|-------------------------------------------------|
| Linux   | `~/.config/neatly/neatly.toml`                     | `~/.local/share/neatly/journal/`                |
| macOS   | `~/Library/Application Support/neatly/neatly.toml` | `~/Library/Application Support/neatly/journal/` |
| Windows | `%APPDATA%\neatly\neatly.toml`                     | `%LOCALAPPDATA%\neatly\journal\`                |

`--config FILE` or `NEATLY_CONFIG` points it at another file.

On Linux the GUI needs X11 or Wayland with OpenGL. If the build stops on missing system
libraries, on Debian/Ubuntu:

```sh
sudo apt install libxkbcommon-dev libwayland-dev libxcursor-dev libxrandr-dev libxi-dev libgl1-mesa-dev
```

## What a rule looks like

```toml
[[rule]]
name = "Invoices"
sources = ["~/Downloads"]
kinds = ["documents"]
name_regex = "(?i)(invoice|receipt|fatura|makbuz|dekont)"
action = "move"
destination = "~/Documents/Invoices/{year}"
```

Rules are tried from top to bottom and the first one that matches a file wins. Inside a
rule every filter has to match. That is most of what there is to learn; the full list of
keys is in [docs/reference.md](docs/reference.md).

## What it does

- **Filters** by extension, kind (images, documents, archives, installers, audio, video),
  name glob, name regex, size, and age by modified or created time.
- **Actions:** `move`, `copy`, `rename`, `trash`, `delete` (needs `allow_delete = true` in
  the rule) and `skip`.
- **Templates** for destinations and new names: `{year}`, `{month}`, `{date}`, `{name}`,
  `{ext}`, `{kind}` and a few more. Relative destinations stay inside the source folder.
- **Conflicts** get a numbered name by default (`report (1).pdf`); per rule you can skip
  instead, or overwrite, in which case the old file goes to the trash first.
- **`neatly watch`** handles new files as they arrive, once they have stopped changing.
  Partial downloads (`.part`, `.crdownload`, ...) are ignored.
- **`--json`** on `plan`, `run` and `undo` for scripts.
- **One binary** per front end, no daemon, no database. The undo journal is a JSON-lines
  file per run.

Measured on this build (Linux x86_64, release profile, stripped): the `neatly` binary is
3.8 MiB and `neatly-gui` is 15 MiB. `neatly plan` and `neatly run` on the 13-file sample
above peaked at about 11 MB resident memory. Larger folders will need more; we have not
measured them.

## How it works

```mermaid
flowchart LR
    A[neatly.toml] --> B[validate]
    B --> C[plan<br/>reads the disk only]
    C -->|neatly plan / Preview| D[show the plan]
    C -->|neatly run / Run| E[execute]
    E --> F[(journal<br/>run-*.jsonl)]
    F -->|neatly undo| G[move files back,<br/>remove empty folders]
    W[neatly watch] -->|settled files| C
```

Planning and execution are separate steps. A plan is a list of intended actions computed
from the rules and the current state of the folders. Execution re-checks each file and
destination right before acting, and appends every change to the journal as soon as it
happens. If the journal cannot be written, the run stops.

Compared with the usual alternative, a shell script or scheduled task that runs `mv`:

|                                       | neatly | `mv` in a script |
|---------------------------------------|:------:|:----------------:|
| Shows what would happen first         |  yes   |  you add it      |
| Undo of the last run                  |  yes   |  no              |
| Name clashes handled                  |  numbered name, skip or overwrite-to-trash | overwrites unless you guard it |
| Ignores downloads still in progress   |  yes   |  you add it      |
| Same config on Linux, macOS, Windows  |  yes   |  usually not     |
| Arbitrary logic                       |  no    |  yes             |

## Safety model

1. **Preview first.** `neatly plan` and the GUI's *Preview* only read the disk.
2. **Only inside the sources.** A file is handled only if it is inside one of the rule's
   source folders, within the configured depth. Paths are canonicalized before the check.
3. **No symlink escapes.** Symbolic links are never followed, neither while scanning nor
   for paths reported by the watcher, and the real folder of every file is checked, so a
   link or junction cannot be used to reach files outside the sources. Symlinks themselves
   are left alone.
4. **neatly's own files are off limits.** The config file and everything in the journal
   folder are never acted on, even inside a source folder.
5. **No dangerous sources.** A filesystem root (`/`, `C:\`) or your home folder itself is
   refused as a source unless you pass `--force`. Organize `~/Downloads`, not `~`.
6. **Recoverable by default.** `trash` uses the system recycle bin. `overwrite` sends the
   old file to the recycle bin before replacing it. `delete` must be confirmed with
   `allow_delete = true` in the rule.
7. **Everything journaled.** Each change is appended to the journal and flushed right after
   it happens.
8. **Re-checked before acting.** Right before handling a file, neatly checks again that it
   is still a regular file and that the destination is still free.

## Undo

Each `neatly run`, and each batch handled by `neatly watch`, writes one journal file
(`run-<timestamp>.jsonl`). `neatly undo` reverses the most recent journal that has not been
undone yet and renames it to `*.undone.jsonl`. Running it again undoes the run before that.

<details>
<summary>The run and undo from the screenshots above</summary>

<p align="center"><img src="assets/cli-run.svg" alt="neatly run output" width="780"></p>
<p align="center"><img src="assets/cli-undo.svg" alt="neatly undo output" width="780"></p>

</details>

- Moves and renames are moved back. If the original place is now taken by a new file, that
  file is left alone and the entry is reported as failed.
- Copies made by the run are removed.
- Folders that neatly created are removed again if they are empty.
- **Trashed files are not restored by undo.** They are reported as *not restorable by
  neatly*; restore them from the recycle bin. Permanently deleted files are gone.

**Stop `neatly watch` before running `neatly undo`.** Otherwise the watcher sees the
restored files as new arrivals and organizes them again.

## The GUI

`neatly-gui` is built with [egui](https://github.com/emilk/egui). It opens the default
config, or the file given as the first argument or in `NEATLY_CONFIG`; if there is none, it
loads the example and offers to save it. You can add, delete and reorder rules, edit each
rule in a form, preview, run (after a confirmation) and undo the last run. The interface
is in English and Turkish; it starts in Turkish when `LANG` begins with `tr`.

The GUI does not run `watch`; use the command line or a login item for that
([how](docs/reference.md#watch-mode-and-starting-at-login)).

## Limitations

What neatly 0.1 does not do, or does not do well:

- **Saving from the GUI drops comments from the TOML file.** The GUI rewrites the file from
  its parsed contents. Keep a copy if your config has comments you care about. The GUI does
  not edit `[settings]` either (it keeps them as they are).
- **Moves are not atomic.** neatly checks that a destination is free right before moving,
  but the move itself is not an atomic no-clobber operation. If another program creates the
  same file in that instant, it could be replaced.
- **Creation time** (`date_field = "created"`) is not available on every file system (some
  Linux file systems, network shares). Where it is missing, age filters on `created` do not
  match and date placeholders fall back to the modified time.
- **Kinds are decided by extension**, not by looking at file contents.
- **Watch mode** only reacts to changes after it starts. When a whole folder is moved into
  a recursively watched folder, files inside it may not be noticed until the next
  `neatly run`. Network drives often do not deliver change notifications at all.
- **Undo is per run and one-shot**, and does not undo changes other programs made
  afterwards.
- **File names that are not valid UTF-8** are skipped with a warning.
- `%VAR%` expansion is applied on every platform, so a literal `%NAME%` in a path is read
  as a variable.
- Command line output is English only; the GUI is English and Turkish.

## Roadmap

Roughly in order:

- Keep comments when saving from the GUI.
- Watch mode in the GUI, with a tray icon.
- `undo --list` and `undo <run>` to pick older runs.
- More filters: content type sniffing, EXIF date for photos, globs on the path, negation.
- More actions: extract archives, run a command.
- Per-rule schedules.
- Packages for winget, Homebrew, Flatpak and Debian.

## Documentation

- [docs/reference.md](docs/reference.md): every config key, actions, conflict policies,
  templates, kinds, recipes, starting `watch` at login on each system, and the command line
  reference with exit codes.
- [neatly.example.toml](neatly.example.toml): the commented example config.
- [CHANGELOG.md](CHANGELOG.md) and [CONTRIBUTING.md](CONTRIBUTING.md).

## License

MIT, see [LICENSE](LICENSE).

---

<p align="center"><sub>Built and maintained at <a href="https://nexnexus.com">NEXNEXUS</a>.</sub></p>
