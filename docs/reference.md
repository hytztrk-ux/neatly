# neatly reference

[Türkçe](reference.tr.md) · [Back to the README](../README.md)

Contents: [How rules work](#how-rules-work) · [Rule reference](#rule-reference) · [Recipes](#recipes) · [Watch mode and starting at login](#watch-mode-and-starting-at-login) · [Command-line reference](#command-line-reference)

## How rules work

- A config has optional `[settings]` and any number of `[[rule]]` tables.
- Every rule names one or more **source folders**, some **filters** and exactly one
  **action**.
- Rules are checked **from top to bottom; the first rule that matches a file wins.** Later
  rules never see that file. Use `action = "skip"` near the top to protect files.
- Within a rule, **all filters must match** (AND). Inside `extensions` and inside `kinds`,
  any entry may match (OR). A rule without filters matches every file in its sources.
- neatly only handles regular **files**. Folders are never moved, and symlinks are never
  followed or touched.
- Hidden files (names starting with `.`), system files (`desktop.ini`, `Thumbs.db`,
  `.DS_Store`), Office lock files (`~$...`) and files that are still downloading
  (`.crdownload`, `.part`, `.partial`, `.download`, `.tmp`, ...) are always ignored.

## Rule reference

### `[settings]`

| Key                 | Default                   | Meaning |
|---------------------|---------------------------|---------|
| `journal_dir`       | platform data folder      | Where undo journals are written. `~` and variables allowed. |
| `settle_seconds`    | `3`                       | `watch` waits until a new file has not changed for this long. |
| `include_hidden`    | `false`                   | Also handle hidden files and look into hidden folders. |
| `ignore_extensions` | `[]`                      | Extra extensions to ignore, e.g. `["torrent"]`. |

### `[[rule]]`

| Key            | Type / example                          | Meaning |
|----------------|-----------------------------------------|---------|
| `name`         | `"Invoices"`                            | Required, unique (case-insensitive). Shown in plans and journals. |
| `enabled`      | `true`                                  | `false` keeps the rule in the file but ignores it. |
| `sources`      | `["~/Downloads", "$DATA/inbox"]`        | Required. Absolute folders, `~` and `$VAR`, `${VAR}`, `%VAR%` are expanded. |
| `recursive`    | `false`                                 | Also look into sub-folders. |
| `max_depth`    | `2`                                     | With `recursive`: 1 = only the folder itself, 2 = one level of sub-folders, ... |
| `extensions`   | `["pdf", "tar.gz"]`                     | File name must end with one of these (case-insensitive, dot optional). |
| `kinds`        | `["images", "documents"]`               | Kind groups, see below. |
| `name_glob`    | `"*invoice*"`                           | Glob on the file name, case-insensitive (`*`, `?`, `[abc]`, `{a,b}`). |
| `name_regex`   | `"(?i)^(fatura\|invoice)"`              | [Rust regex](https://docs.rs/regex/latest/regex/#syntax), searched anywhere in the file name. Case-sensitive unless you add `(?i)`. |
| `size_min`     | `"10MB"`                                | At least this big (inclusive). |
| `size_max`     | `"1.5GiB"`                              | At most this big (inclusive). |
| `older_than`   | `"30d"`                                 | File date is at least this long ago. |
| `newer_than`   | `"2h"`                                  | File date is less than this long ago. |
| `date_field`   | `"modified"` or `"created"`             | Which date the age filters **and** the date placeholders use. Default `modified`. |
| `action`       | `"move"`                                | `move`, `copy`, `rename`, `trash`, `delete` or `skip`. |
| `destination`  | `"~/Documents/Invoices/{year}"`         | Folder template for `move` and `copy`. Relative paths are resolved inside the source folder where the file was found. |
| `rename_to`    | `"{date}_{name}.{ext}"`                 | New file name for `rename`; optional for `move` and `copy`. No `/` or `\`. |
| `on_conflict`  | `"rename"`                              | When the destination exists: `rename`, `skip` or `overwrite`. |
| `allow_delete` | `false`                                 | Must be `true` for `action = "delete"`. |

Unknown keys are errors, so a typo such as `olderthan` is reported by `neatly validate`
instead of being silently ignored.

### Actions

| Action   | What happens | Undo |
|----------|--------------|------|
| `move`   | Moves the file into `destination` (renamed with `rename_to` if set). Missing folders are created. Works across drives (copy, then remove). | Moved back; folders neatly created are removed if empty. |
| `copy`   | Copies into `destination`; the original stays. Modification time is preserved. | The copy is removed (only if it still has the original's size). |
| `rename` | Renames the file in its folder using `rename_to`. | Renamed back. |
| `trash`  | Sends the file to the system recycle bin / trash. | Reported; restore it from the recycle bin. |
| `delete` | Deletes permanently. Requires `allow_delete = true`. | Not possible. |
| `skip`   | Leaves the file alone, and stops later rules from touching it. | Nothing to undo. |

### Conflict policies (`on_conflict`)

| Policy      | Behaviour |
|-------------|-----------|
| `rename`    | Default. Uses a free numbered name: `report (1).pdf`, `report (2).pdf`, ... Also used when two files of the same run would land on the same name. |
| `skip`      | The file stays where it is. |
| `overwrite` | The existing destination file is **sent to the trash first**, then replaced. It is never deleted outright. If the existing entry is a folder, neatly uses a numbered name instead. |

Conflicts are checked when planning and checked again right before each file is handled,
because something may have changed in between.

### Templates

`destination` and `rename_to` may contain placeholders:

| Placeholder  | Example         | Notes |
|--------------|-----------------|-------|
| `{year}`     | `2026`          | From the file's date (`date_field`), local time. |
| `{month}`    | `03`            | Two digits. |
| `{day}`      | `07`            | Two digits. |
| `{hour}`     | `09`            | Two digits, 24h. |
| `{minute}`   | `05`            | Two digits. |
| `{date}`     | `2026-03-07`    | |
| `{name}`     | `Fatura Mart`   | File name without the last extension. |
| `{ext}`      | `pdf`           | Last extension without the dot, as written. Empty if none (a trailing `.` is then dropped). |
| `{filename}` | `Fatura Mart.pdf` | |
| `{kind}`     | `documents`     | Kind group, or `other`. |
| `{rule}`     | `Invoices`      | The rule's name. |

Write `{{` and `}}` for literal braces. Values are sanitized so that they can never add path
separators: a rule named `a/b` renders `{rule}` as `a_b`. Unknown placeholders are reported
by `neatly validate`.

### Sizes and durations

- **Sizes:** `500`, `500B`, `10KB`, `25MB`, `2GB`, `1TB` are decimal (1 KB = 1000 bytes);
  `KiB`, `MiB`, `GiB`, `TiB` are binary (1 KiB = 1024 bytes). Case-insensitive, decimals
  allowed (`1.5GB`).
- **Durations:** a number with a unit, combinable: `45s`, `90m` or `90min`, `12h`, `30d`,
  `2w`, `6mo` (30 days each), `1y` (365 days), `1d12h`. A unit is required.

### Kind groups

| Kind         | Extensions |
|--------------|------------|
| `images`     | jpg jpeg png gif bmp webp tif tiff heic heif avif svg ico raw cr2 cr3 nef arw dng orf rw2 psd xcf |
| `documents`  | pdf doc docx odt rtf txt md xls xlsx ods csv ppt pptx odp epub mobi pages numbers key tex xps |
| `archives`   | zip rar 7z tar gz tgz bz2 tbz2 xz txz zst lz lzma cab iso |
| `installers` | exe msi msix msixbundle appx appxbundle dmg pkg mpkg deb rpm appimage flatpakref snap apk aab |
| `audio`      | mp3 wav flac aac ogg oga opus m4a wma aif aiff alac mid midi amr |
| `video`      | mp4 m4v mkv mov avi webm wmv flv mpg mpeg 3gp ogv vob |

Kinds are decided by extension only; file contents are not inspected.

## Recipes

A complete, commented example is in [`neatly.example.toml`](../neatly.example.toml)
(the same file `neatly init` writes).

**Invoices into per-year folders**

```toml
[[rule]]
name = "Invoices"
sources = ["~/Downloads"]
kinds = ["documents"]
name_regex = "(?i)(invoice|receipt|fatura|makbuz|dekont)"
action = "move"
destination = "~/Documents/Invoices/{year}"
```

**Old installers to the recycle bin**

```toml
[[rule]]
name = "Old installers"
sources = ["~/Downloads"]
kinds = ["installers"]
older_than = "30d"
action = "trash"
```

**Screenshots into one folder per month, date-stamped**

```toml
[[rule]]
name = "Screenshots"
sources = ["~/Desktop"]
kinds = ["images"]
name_regex = "(?i)^(screenshot|screen shot|ekran görüntüsü)"
action = "move"
destination = "~/Pictures/Screenshots/{year}-{month}"
rename_to = "{date}_{name}.{ext}"
```

**Protect anything marked "keep"** (put this first)

```toml
[[rule]]
name = "Keep marked files"
sources = ["~/Downloads", "~/Desktop"]
name_regex = "(?i)(keep|sakla)"
action = "skip"
```

**Sort what is left in Downloads by kind, inside Downloads**

```toml
[[rule]]
name = "Sort the rest"
sources = ["~/Downloads"]
older_than = "2w"
kinds = ["images", "documents", "archives", "audio", "video"]
action = "move"
destination = "Sorted/{kind}"     # relative: ~/Downloads/Sorted/images, ...
```

**Back up photos from a camera folder, keeping the original**

```toml
[[rule]]
name = "Photo backup"
sources = ["D:/Camera"]
recursive = true
kinds = ["images", "video"]
action = "copy"
destination = "E:/Backup/Photos/{year}/{month}"
on_conflict = "skip"
```

**Huge files that clog Downloads**

```toml
[[rule]]
name = "Big files"
sources = ["~/Downloads"]
size_min = "2GB"
action = "move"
destination = "~/Large files"
```

**Permanently delete temporary exports** (only if you are sure)

```toml
[[rule]]
name = "Delete exports"
sources = ["~/Exports"]
name_glob = "export-*.csv"
older_than = "7d"
action = "delete"
allow_delete = true
```

## Watch mode and starting at login

```sh
neatly watch               # Ctrl+C (or SIGTERM) stops after the current batch
neatly watch --settle 10   # wait 10 s of silence before touching a new file
```

`watch` uses the operating system's file notifications (inotify, FSEvents,
ReadDirectoryChangesW) for every source folder. A new or changed file is handled once it has
not changed for `settle_seconds` (default 3), so files that are still downloading are left
alone; partial-download extensions are ignored anyway. Files that already existed when
`watch` started are not touched; run `neatly run` once for those. Files that neatly itself
just produced are ignored for a short while, so rename rules cannot loop.

To keep neatly running in the background, start `neatly watch` at login.

### Windows

Simplest: press `Win+R`, type `shell:startup`, and create a shortcut there with this target:

```text
C:\Tools\neatly.exe watch
```

To run it without a console window, use Task Scheduler instead:

```powershell
$action  = New-ScheduledTaskAction -Execute "C:\Tools\neatly.exe" -Argument "watch"
$trigger = New-ScheduledTaskTrigger -AtLogOn
Register-ScheduledTask -TaskName "neatly watch" -Action $action -Trigger $trigger `
  -Settings (New-ScheduledTaskSettingsSet -ExecutionTimeLimit 0) -Description "Tidy folders with neatly"
```

### macOS

Create `~/Library/LaunchAgents/org.neatly.watch.plist` (adjust the path to `neatly`):

```xml
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>Label</key><string>org.neatly.watch</string>
  <key>ProgramArguments</key>
  <array>
    <string>/usr/local/bin/neatly</string>
    <string>watch</string>
  </array>
  <key>RunAtLoad</key><true/>
  <key>KeepAlive</key><true/>
  <key>StandardOutPath</key><string>/tmp/neatly-watch.log</string>
  <key>StandardErrorPath</key><string>/tmp/neatly-watch.log</string>
</dict>
</plist>
```

Then `launchctl load ~/Library/LaunchAgents/org.neatly.watch.plist`. macOS may ask you to
grant neatly access to Downloads, Desktop or Documents the first time.

### Linux (systemd user service)

Create `~/.config/systemd/user/neatly-watch.service`:

```ini
[Unit]
Description=neatly: tidy folders with rules

[Service]
ExecStart=%h/.local/bin/neatly watch --no-color
Restart=on-failure

[Install]
WantedBy=default.target
```

Then `systemctl --user enable --now neatly-watch.service`, and follow the log with
`journalctl --user -u neatly-watch -f`.

## Command-line reference

```text
neatly [OPTIONS] <COMMAND>

Commands:
  init      Write a commented example config file (--overwrite to replace)
  validate  Check the config file for mistakes
  plan      Show what `run` would do, without changing anything (--json)
  run       Apply the rules now (every change is journaled for `undo`) (--json)
  undo      Reverse the most recent run (--json)
  watch     Watch the source folders and tidy new files as they arrive (--settle SECONDS)

Options:
  -c, --config <FILE>      Config file [env: NEATLY_CONFIG]
      --journal-dir <DIR>  Folder for undo journals [env: NEATLY_JOURNAL_DIR]
      --force              Allow a filesystem root or your home folder itself as a source
      --no-color           Disable colored output (NO_COLOR is honored too)
```

**Exit codes:** `0` success (also "nothing to do" / "nothing to undo"), `1` some operations
failed or a runtime error occurred, `2` invalid configuration or usage.

`neatly plan --json` prints the plan as JSON, for scripts. For a home folder in `/tmp/neatly-json/home` with one invoice in Downloads:

```json
{
  "generated_at": "2026-11-23T00:12:52.259211649+03:00",
  "actions": [
    {
      "rule": "Invoices",
      "rule_index": 1,
      "action": "move",
      "source": "/tmp/neatly-json/home/Downloads/fatura-ekim-2026.pdf",
      "destination": "/tmp/neatly-json/home/Documents/Invoices/2026/fatura-ekim-2026.pdf",
      "on_conflict": "rename",
      "size": 86212
    }
  ],
  "warnings": []
}
```

