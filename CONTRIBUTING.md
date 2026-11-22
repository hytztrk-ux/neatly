# Contributing to neatly

Thanks for your interest! Bug reports, ideas, documentation fixes and code are all welcome.
Türkçe yazmak da serbesttir; issue ve pull request'lerde Türkçe ya da İngilizce
kullanabilirsiniz.

## Reporting bugs

Please include:

- your operating system and neatly version (`neatly --version`),
- the relevant part of your config,
- what you expected and what happened, ideally with the output of `neatly plan`.

Because neatly moves real files, please describe how to reproduce the problem with a test
folder rather than your real Downloads folder.

## Development setup

You need a stable Rust toolchain (1.95 or newer).

```sh
cargo build --workspace
cargo test --workspace
```

The workspace has three crates:

| Crate         | What it is |
|---------------|------------|
| `neatly-core` | The library: config, matching, planning, execution, undo journal, watcher. All logic goes here. |
| `neatly-cli`  | The `neatly` binary: argument parsing and output only. |
| `neatly-gui`  | The `neatly-gui` binary (egui/eframe): a thin front end over `neatly-core`. |

On Linux, building the GUI may need X11/Wayland development packages; see the CI workflow
for the exact list we install.

## Before you open a pull request

Please make sure these pass, exactly as CI runs them:

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

Guidelines:

- **Safety first.** neatly must never touch files outside the configured sources, never
  follow symlinks out of them, and never lose data without an explicit opt-in. Changes that
  affect execution need tests on temporary directories.
- **Tests must not touch the real home folder or the real recycle bin.** Use the `Sandbox`
  helper in `crates/neatly-core/tests/common` (fake home, folder-backed trash).
- **Keep the GUI thin.** Put logic in `neatly-core` so the CLI and GUI behave the same.
- **Document user-visible changes** in `README.md`, `README.tr.md`, `docs/reference.md`,
  `docs/reference.tr.md` and `CHANGELOG.md`.
  If you change the example config, update both `neatly.example.toml` and
  `crates/neatly-core/src/example.toml` (a test checks that they are identical).
- Use clear commit messages; small, focused pull requests are easier to review.

## Releasing (maintainers)

1. Update the version in the workspace `Cargo.toml` and the `CHANGELOG.md`.
2. Tag the commit: `git tag v0.1.0 && git push --tags`.
3. The release workflow builds binaries for Linux, Windows and macOS and attaches them to
   a GitHub release.

## License

By contributing, you agree that your contributions are licensed under the MIT license.
