# Changelog

All notable changes to this project are documented in this file.
The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and the
project uses [Semantic Versioning](https://semver.org/).

## [Unreleased]

## [0.1.0] - 2026-11-22

First public release.

### Added

- Rule file in TOML with `[settings]` and `[[rule]]` tables; unknown keys are rejected.
- Sources with `~` and `$VAR` / `${VAR}` / `%VAR%` expansion, optional recursion and
  maximum depth.
- Filters: extensions, name glob, name regex, minimum/maximum size, age (older/newer than)
  by modified or created time, and kind groups (images, documents, archives, installers,
  audio, video).
- Actions: move, copy, rename (template), trash (system recycle bin), delete (requires
  `allow_delete = true`) and skip. First matching rule wins.
- Destination and rename templates with `{year}`, `{month}`, `{day}`, `{hour}`,
  `{minute}`, `{date}`, `{name}`, `{ext}`, `{filename}`, `{kind}` and `{rule}`; relative
  destinations resolve inside the source folder.
- Conflict policies per rule: numbered rename (default), skip, overwrite (old file goes to
  the trash first).
- Two-phase design: side-effect free planning, then execution with a JSON-lines undo
  journal; `undo` reverses the most recent run.
- Folder watcher with a settle delay; partial downloads and temporary files are ignored.
- Safety rules: only files inside the sources, no symlink escapes, config and journal
  files are protected, filesystem roots and the home folder are refused without `--force`.
- `neatly` command line: `init`, `validate`, `plan` (with `--json`), `run`, `undo`,
  `watch`; documented exit codes.
- `neatly-gui` desktop app (egui) in English and Turkish: edit rules, preview, run, undo.
- English and Turkish documentation, CI for Linux, Windows and macOS, release workflow.

[Unreleased]: https://github.com/hytztrk-ux/neatly/compare/v0.1.0...HEAD
[0.1.0]: https://github.com/hytztrk-ux/neatly/releases/tag/v0.1.0
