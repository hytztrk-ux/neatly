<p align="center">
  <img src="assets/banner.svg" alt="neatly：基于规则的文件整理工具。先预览，可撤销，单个二进制文件。" width="860">
</p>

<p align="center">
  你在 TOML 文件里写几条规则；neatly 告诉你它打算移动什么，在你同意后执行，并且可以把一切恢复原样。
</p>

<p align="center">
  <a href="https://github.com/hytztrk-ux/neatly/actions/workflows/ci.yml"><img src="https://github.com/hytztrk-ux/neatly/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-blue.svg" alt="License: MIT"></a>
  <img src="https://img.shields.io/badge/rust-1.95%2B-orange.svg" alt="Rust 1.95+">
  <img src="https://img.shields.io/badge/platform-Linux%20%7C%20macOS%20%7C%20Windows-lightgrey.svg" alt="Platforms: Linux, macOS, Windows">
</p>

<p align="center"><a href="README.md">English</a> · <a href="README.tr.md">Türkçe</a> · <b>简体中文</b></p>

> 本文为英文 README 的翻译。如有出入，以[英文版](README.md)为准。

---

一个乱糟糟的下载文件夹、针对它的整理计划，此时还什么都没动：

<p align="center"><img src="assets/cli-plan.svg" alt="对示例下载和桌面文件夹执行 neatly plan 的输出" width="780"></p>

`neatly run` 执行这个计划。同样两个文件夹的前后对比：

<p align="center"><img src="assets/before-after.svg" alt="neatly run 前后的文件夹树" width="780"></p>

`.part` 文件是正在下载的文件，被忽略了；`keep-passport-scan.pdf` 受一条 `skip` 规则保护；41 天前的安装包进了回收站；`.deb` 只有五天，所以没有规则匹配它。

不想编辑 TOML 的人还可以用桌面应用。它和命令行使用同一个库：

<p align="center"><img src="assets/gui-preview.png" alt="neatly-gui 显示计划预览" width="860"></p>

以上所有截图都来自在一个临时主目录上运行的发布版本。执行和撤销的输出在下文的[撤销](#撤销)部分。

## 快速开始

Linux、macOS 和 Windows 的预编译二进制文件在 [Releases 页面](https://github.com/hytztrk-ux/neatly/releases)。从源码编译需要 Rust 1.95 或更高版本：

```sh
git clone https://github.com/hytztrk-ux/neatly
cd neatly
cargo build --release
# target/release/neatly 和 target/release/neatly-gui
```

只安装命令行工具：
`cargo install --git https://github.com/hytztrk-ux/neatly neatly-cli`。

然后：

```sh
neatly init        # 生成一个带注释的示例配置，并打印它的位置
neatly validate    # 检查配置
neatly plan        # 显示将会发生什么；不做任何改动
neatly run         # 执行，并写入撤销日志
neatly undo        # 把上一次执行的所有改动恢复原样
```

`neatly init` 生成的示例配置就是上面截图中用的那个。编辑它，再次运行 `neatly plan`，反复调整直到计划看起来正确。

| 系统 | 配置文件 | 撤销日志 |
|---------|----------------------------------------------------|-------------------------------------------------|
| Linux   | `~/.config/neatly/neatly.toml`                     | `~/.local/share/neatly/journal/`                |
| macOS   | `~/Library/Application Support/neatly/neatly.toml` | `~/Library/Application Support/neatly/journal/` |
| Windows | `%APPDATA%\neatly\neatly.toml`                     | `%LOCALAPPDATA%\neatly\journal\`                |

用 `--config FILE` 或 `NEATLY_CONFIG` 可以指定其他配置文件。

在 Linux 上，图形界面需要 X11 或 Wayland 以及 OpenGL。如果编译因缺少系统库而中断，在 Debian/Ubuntu 上：

```sh
sudo apt install libxkbcommon-dev libwayland-dev libxcursor-dev libxrandr-dev libxi-dev libgl1-mesa-dev
```

## 规则长什么样

```toml
[[rule]]
name = "Invoices"
sources = ["~/Downloads"]
kinds = ["documents"]
name_regex = "(?i)(invoice|receipt|fatura|makbuz|dekont)"
action = "move"
destination = "~/Documents/Invoices/{year}"
```

规则从上到下依次尝试，第一条匹配某个文件的规则生效。在一条规则内部，所有过滤条件都必须匹配。需要学的基本就这些；完整的配置项列表见 [docs/reference.md](docs/reference.md)。

## 功能

- **过滤条件：** 扩展名、类型（图片、文档、压缩包、安装包、音频、视频）、文件名通配符、文件名正则、大小，以及按修改时间或创建时间计算的文件年龄。
- **操作：** `move`、`copy`、`rename`、`trash`、`delete`（需要在规则中设置 `allow_delete = true`）和 `skip`。
- **模板**，用于目标位置和新文件名：`{year}`、`{month}`、`{date}`、`{name}`、`{ext}`、`{kind}` 等。相对路径的目标位置保持在源文件夹之内。
- **冲突**默认会得到带编号的名称（`report (1).pdf`）；也可以按规则设置为跳过，或者覆盖，覆盖时旧文件会先进入回收站。
- **`neatly watch`** 在新文件到达并停止变化后处理它们。未完成的下载（`.part`、`.crdownload` 等）会被忽略。
- `plan`、`run` 和 `undo` 都支持 **`--json`**，方便脚本使用。
- 每个前端**一个二进制文件**，没有守护进程，没有数据库。撤销日志是每次执行一个的 JSON-lines 文件。

在本版本上实测（Linux x86_64，发布配置，已 strip）：`neatly` 二进制文件为 3.8 MiB，`neatly-gui` 为 15 MiB。对上面 13 个文件的示例运行 `neatly plan` 和 `neatly run`，常驻内存峰值约 11 MB。更大的文件夹需要更多内存；我们还没有测量过。

## 工作原理

```mermaid
flowchart LR
    A[neatly.toml] --> B[校验]
    B --> C[计划<br/>只读取磁盘]
    C -->|neatly plan / 预览| D[显示计划]
    C -->|neatly run / 执行| E[执行]
    E --> F[(日志<br/>run-*.jsonl)]
    F -->|neatly undo| G[把文件移回原处，<br/>删除空文件夹]
    W[neatly watch] -->|已稳定的文件| C
```

计划和执行是分开的两步。计划是根据规则和文件夹当前状态计算出的一组预定操作。执行时会在动手前重新检查每个文件和目标位置，并在每次改动发生后立即追加到日志中。如果日志无法写入，执行就会停止。

与常见的替代方案（运行 `mv` 的 shell 脚本或计划任务）相比：

|                                       | neatly | 脚本里的 `mv` |
|---------------------------------------|:------:|:----------------:|
| 先显示将会发生什么 | 是 | 需要自己加 |
| 撤销上一次执行 | 是 | 否 |
| 处理重名 | 编号命名、跳过或覆盖（旧文件进回收站） | 不加防护就会覆盖 |
| 忽略仍在下载的文件 | 是 | 需要自己加 |
| Linux、macOS、Windows 使用同一份配置 | 是 | 通常不行 |
| 任意逻辑 | 否 | 是 |

## 安全模型

1. **先预览。** `neatly plan` 和图形界面中的*预览*只读取磁盘。
2. **只在源文件夹内。** 只有位于规则某个源文件夹内、且在配置深度以内的文件才会被处理。检查前会先把路径规范化。
3. **不会通过符号链接逃逸。** 无论是扫描时还是监视器报告的路径，都从不跟随符号链接，并且会检查每个文件的真实所在文件夹，所以无法利用链接或 junction 访问源文件夹之外的文件。符号链接本身保持不动。
4. **neatly 自己的文件不会被处理。** 配置文件和日志文件夹中的所有内容永远不会被操作，即使它们位于源文件夹内。
5. **拒绝危险的源。** 文件系统根目录（`/`、`C:\`）或你的主目录本身会被拒绝作为源，除非你加上 `--force`。整理 `~/Downloads`，而不是 `~`。
6. **默认可恢复。** `trash` 使用系统回收站。`overwrite` 在替换前把旧文件送进回收站。`delete` 必须在规则中用 `allow_delete = true` 确认。
7. **一切都有日志。** 每次改动都会在发生后立即追加到日志并刷新到磁盘。
8. **动手前再次检查。** 在处理文件前一刻，neatly 会再次确认它仍然是普通文件，并且目标位置仍然空闲。

## 撤销

每次 `neatly run`，以及 `neatly watch` 处理的每一批文件，都会写入一个日志文件（`run-<timestamp>.jsonl`）。`neatly undo` 会撤销最近一个尚未撤销的日志，并把它重命名为 `*.undone.jsonl`。再次运行会撤销更早的一次。

<details>
<summary>上面截图中的执行和撤销</summary>

<p align="center"><img src="assets/cli-run.svg" alt="neatly run 的输出" width="780"></p>
<p align="center"><img src="assets/cli-undo.svg" alt="neatly undo 的输出" width="780"></p>

</details>

- 移动和重命名的文件会被移回。如果原位置现在已被新文件占用，那个文件保持不动，该条目被报告为失败。
- 执行时复制出的文件会被删除。
- neatly 创建的文件夹如果为空，会被再次删除。
- **撤销不会恢复已移入回收站的文件。** 它们会被报告为*neatly 无法恢复*；请从回收站中恢复。永久删除的文件就彻底没了。

**运行 `neatly undo` 之前，请先停止 `neatly watch`。** 否则监视器会把恢复的文件当成新到达的文件，再次整理它们。

## 图形界面

`neatly-gui` 基于 [egui](https://github.com/emilk/egui) 构建。它会打开默认配置，或者第一个参数或 `NEATLY_CONFIG` 指定的文件；如果都没有，就加载示例配置并提示你保存。你可以添加、删除和重新排序规则，在表单中编辑每条规则，预览，执行（需确认），以及撤销上一次执行。界面支持英文和土耳其文；当 `LANG` 以 `tr` 开头时以土耳其文启动。

图形界面不运行 `watch`；请使用命令行或登录启动项来运行它（[方法](docs/reference.md#watch-mode-and-starting-at-login)）。

## 局限

neatly 0.1 不做或做得不好的事情：

- **从图形界面保存会丢失 TOML 文件中的注释。** 图形界面根据解析后的内容重写文件。如果你的配置中有重要的注释，请保留一份副本。图形界面也不编辑 `[settings]`（会原样保留）。
- **移动不是原子操作。** neatly 会在移动前一刻检查目标位置是否空闲，但移动本身不是原子的“不覆盖”操作。如果另一个程序恰好在那一瞬间创建了同名文件，它可能会被替换。
- **创建时间**（`date_field = "created"`）并非在所有文件系统上都可用（部分 Linux 文件系统、网络共享）。在不可用时，基于 `created` 的年龄过滤不会匹配，日期占位符会退回到修改时间。
- **类型由扩展名决定**，不会检查文件内容。
- **监视模式**只响应启动之后的变化。当整个文件夹被移入一个递归监视的文件夹时，其中的文件可能要到下一次 `neatly run` 才会被注意到。网络驱动器通常根本不发送变更通知。
- **撤销按次进行，且只能撤销一次**，也不会撤销其他程序之后做的改动。
- **不是有效 UTF-8 的文件名**会被跳过，并给出警告。
- `%VAR%` 展开在所有平台上都生效，所以路径中字面的 `%NAME%` 会被当作变量读取。
- 命令行输出只有英文；图形界面支持英文和土耳其文。

## 路线图

大致按顺序：

- 从图形界面保存时保留注释。
- 在图形界面中提供监视模式，带托盘图标。
- `undo --list` 和 `undo <run>`，用来选择更早的执行。
- 更多过滤条件：内容类型识别、照片的 EXIF 日期、路径通配符、取反。
- 更多操作：解压压缩包、运行命令。
- 按规则设置计划。
- winget、Homebrew、Flatpak 和 Debian 软件包。

## 文档

- [docs/reference.md](docs/reference.md)：每个配置项、操作、冲突策略、模板、类型、示例配方、在各系统上登录时启动 `watch`，以及带退出码的命令行参考。
- [neatly.example.toml](neatly.example.toml)：带注释的示例配置。
- [CHANGELOG.md](CHANGELOG.md) 和 [CONTRIBUTING.md](CONTRIBUTING.md)。

## 许可证

MIT，见 [LICENSE](LICENSE)。

---

<p align="center"><sub>由 <a href="https://nexnexus.com">NEXNEXUS</a> 开发和维护。</sub></p>
