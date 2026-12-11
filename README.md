<div align="center">

# Maozi

**A hat for your duck.**

Native GPU-accelerated desktop GUI wrapper over [Yazi](https://yazi-rs.github.io/) (`>= 26.9.1`) built in Rust with `eframe` / `egui`.

[![Rust 2024](https://img.shields.io/badge/rust-edition%202024-orange.svg)](#requirements)
[![Yazi >= 26.9.1](https://img.shields.io/badge/yazi-%3E%3D%2026.9.1-blue.svg)](#requirements)
[![Platforms](https://img.shields.io/badge/platform-macOS%20%7C%20Linux%20%7C%20Windows-lightgrey.svg)](#features)
[![License: MIT](https://img.shields.io/badge/license-MIT-green.svg)](LICENSE)

<img src="assets/gh/preview.png" alt="Maozi desktop GUI over Yazi showing 3-column Miller view, syntax-highlighted Markdown preview, and status bar" width="900" />

</div>

---

Maozi runs an isolated headless Yazi instance in a hidden pseudo-terminal and drives tabs, navigation, sorting, selection, yanking/pasting, Trash/delete, plugins, and Undo through `ya exec` — delivering a fast native desktop interface with zero browser wrapper.

## Table of Contents

- [Features](#features)
- [Requirements](#requirements)
- [Build & Run](#build--run)
- [Packaging & Install](#packaging--install)
- [Configuration & Lua Extensions](#configuration--lua-extensions)
- [Workspace Architecture](#workspace-architecture)
- [Verification & Tests](#verification--tests)
- [License](#license)

---

## Features

### Yazi-Backed Core & Split Panes
- **3-Column Miller Layout:** Classic `Parent | Current | Preview` columns with draggable splitters and virtualized directory rendering.
- **Split Panes (`Cmd+\` / `Cmd+Shift+\`):** Side-by-side or stacked dual file panes sharing a live right-hand preview pane (`Tab` to switch focus, `F6` to copy selection across panes, `Cmd+P` to toggle preview).
- **Tabs & Fast Navigation:** Yazi-backed tabs (`t`, `1`–`9`, `[`, `]`, `w`), clickable breadcrumbs and path bar (`Cmd+L`), live filtering (`/` or `f`), deep filename/content search (`S` / `Cmd+Shift+F`), and Zoxide jump.

### Native Preview & Standalone Quick Look (`maozi-quicklook` / `maozi-ql`)
- **Text, Code & Metadata:** Syntax-highlighted previews with line numbers, line wrapping, inline Quick Look text editor, and collapsible `METADATA` inspector (kind, size, timestamps, permissions, default application, SHA-256).
- **Documents:** Multi-page PDF rasterization (`CoreGraphics` on macOS, `pdftoppm` / `pdfinfo` fallback elsewhere) and Office previews (`docx`, `xlsx`, `pptx`, `odt`, `ods`, `odp`, `rtf` via built-in XML/RTF extractor and optional LibreOffice layout pagination).
- **Media, Disk Images & Binaries:** GPU-scaled still images with a bounded LRU cache, SVG rendering, RAW/HEIC & macOS `hdiutil` disk-image inspection, hex dump viewer for binaries, and video/audio playback (`ffmpeg`/`ffprobe` + `cpal`).
- **Archives:** Archive entry inspection (`zip`, `tar`, `7z`) and undoable in-place extraction with a built-in pure-Rust ZIP reader fallback.

### File Operations & Universal Undo
- **Full File Workflow:** Multi-select (`Space`, `v`), copy/cut/paste (`y`/`x`/`p`/`P`) with conflict detection, create (`a`), rename (`r`), open with default/selected app, reveal in file manager, OS Trash (`d` / `Delete` / `Backspace`), and permanent delete (`D`).
- **Universal Undo (`Cmd+Z` / `Ctrl+Z`):** Reverts Trash deletions (file-identity matching across macOS `~/.Trash`, XDG Trash with `.trashinfo` cleanup, and Windows Trash), renames, creations, and copy/move operations.

### Yazi-First Config & Terminal-Styled Settings (`Cmd+,` / `F1` / `⚙`)
- **Non-Destructive Overlays:** Reads `~/.config/yazi/` untouched (`yazi.toml`, `keymap.toml`, `theme.toml`, flavors, `init.lua`, `package.toml`, `plugins/`) and stores Maozi overrides in `~/.config/maozi/{config.toml, keymap.toml, theme.toml}`.
- **Settings Modal:** Dedicated tabs for **General** (`[mgr]`/`[preview]`/`[tools]`), **Appearance** (themes, Yazi flavors, validated font picker, configurable toolbar styles and SVG icons), **Keybindings** (`Yazi + GUI Extras` or `Strict Yazi Defaults` with live chord capture and which-key hints), **Plugins**, and **Config Files**.

### Cross-Platform Platform Layer (`maozi-platform`)
- Clean isolation of macOS, Linux, and Windows integrations (file/app/terminal launchers, OS Trash, MIME extension & magic-byte sniffing, font discovery, archive/media/PDF/Office helpers, and external CLI overrides via `[tools]` or `MAOZI_TOOL_*`).

---

## Requirements

### Required
- **Rust toolchain** (Cargo workspace using **Rust edition 2024**)
- **`yazi` and `ya`** (`>= 26.9.1`) on `PATH` (or configured via `[tools]` / `MAOZI_TOOL_YAZI` & `MAOZI_TOOL_YA`)
- **macOS:** Xcode Command Line Tools (`CoreFoundation`, `CoreServices`, `CoreGraphics`, `ImageIO` frameworks)

### Optional CLI Tools
Maozi resolves optional binaries via `MAOZI_TOOL_<NAME>`, `[tools]` in `~/.config/maozi/config.toml`, `PATH`, and OS standard locations, falling back to built-in Rust or native OS handlers where supported:

| Purpose | Optional Binaries | Built-in / OS Fallback |
| --- | --- | --- |
| Media & video Quick Look | `ffmpeg`, `ffprobe` | `ImageIO` on macOS / `image` crate for still images |
| PDF preview (non-macOS) | `pdftoppm`, `pdfinfo` | `CoreGraphics` on macOS |
| Office layout pagination | `soffice` / `libreoffice` | Pure-Rust OOXML/ODF/RTF text & metadata extractor |
| SVG rasterization | `rsvg-convert` | `qlmanage -t` on macOS; SVG dimension parser |
| Fast search & jump | `fd`, `rg`, `zoxide` | Built-in Rust directory walk & matcher for search |
| Archives & inspection | `unzip`, `tar`, `7zz` / `7z`, `zipinfo`, `file` | Pure-Rust ZIP reader & magic-byte MIME sniffer |

---

## Build & Run

```sh
# Build and launch the desktop GUI in the current working directory
cargo run --locked

# Start in a specific directory
cargo run --locked -- /path/to/directory

# Run the standalone Quick Look viewer binary directly on files
cargo run --locked -p maozi-quicklook --bin maozi-ql -- /path/to/file

# Launch with an auto-generated showcase workspace (PDF, DOCX, PNG, JPG, SVG, ZIP, code, bin)
cargo run --locked -- --demo
```

### CLI Options (`maozi`)

```text
maozi [OPTIONS] [DIR]

OPTIONS:
  --cwd-file <PATH>            Write last active directory on quit
  --demo                       Generate showcase file tree and launch Maozi in it
  --demo-dir <PATH>            Use a custom directory for the generated demo tree
  --demo-only                  Generate demo file tree, print its path, and exit
  --list-bundled-plugins       List third-party Yazi plugins bundled with Maozi
  --install-plugin <NAME|all>  Install a bundled plugin into Yazi config
  --install-plugins            Install all bundled plugins into Yazi config
  --no-keymap                  Do not add default binding to keymap.toml
  -h, --help                   Show this help message
```

---

## Packaging & Install

Use [Makefile](Makefile) (which wraps [scripts/install.sh](scripts/install.sh) and platform image tools) to build app bundles, disk images, tarballs, and system installations:

- **macOS:** builds and ad-hoc signs `Maozi.app` (`Info.plist`, generated `AppIcon.icns`, `maozi`, `maozi-ql`, and `Contents/Resources/third-party/yazi-plugins`), packages `dist/Maozi-<version>-<arch>.dmg` and `.tar.gz`, and installs into `/Applications/Maozi.app` + `/usr/local/bin` (or `~/Applications` + `~/.local/bin` with `--user`).
- **Linux:** stages/installs `maozi`, `maozi-ql`, `third-party/yazi-plugins` under `share/maozi/`, application icon, and `maozi.desktop` into `/usr/local` (or `~/.local` with `--user`).

```sh
make help               # List all build, packaging, demo & install targets
make package            # Build Maozi.app + .dmg (macOS) and .tar.gz under dist/
make install            # Install system-wide (macOS: /Applications; Linux: /usr/local)
make install-user       # Install for current user without sudo
make uninstall          # Remove system-wide install (or make uninstall-user)
make demo               # Generate demo tree and launch Maozi GUI
```

---

## Configuration & Lua Extensions

### Config Paths
- **Base Yazi config:** `$YAZI_CONFIG_HOME` or `~/.config/yazi/` (`%APPDATA%\yazi\config` on Windows)
- **Maozi overlay:** `$MAOZI_CONFIG_HOME` or `~/.config/maozi/{config.toml, keymap.toml, theme.toml}` (`%APPDATA%\maozi` on Windows)
- **Tool path overrides:** Set `[tools]` in `~/.config/maozi/config.toml` or export `MAOZI_TOOL_<TOOL_NAME>` (e.g., `MAOZI_TOOL_FFMPEG`, `MAOZI_TOOL_YAZI`).

### Third-Party Yazi Plugins & `_G.maozi` Lua API
Bundled plugins (`third-party/yazi-plugins/`: `restore`, `native-trash`) or external `*.yazi` plugins under `$MAOZI_PLUGINS_DIR` can be inspected and installed via **Settings → Plugins** or CLI:

```sh
cargo run --locked -- --list-bundled-plugins
cargo run --locked -- --install-plugin restore
```

Inside `~/.config/yazi/init.lua` and Yazi plugins, `_G.maozi` exposes GUI integration (`maozi.is_gui == true`):

- `maozi.notify(title, content, level)` / `ya.notify { ... }` — push toast notifications
- `maozi.set_badge(path, text, color)` / `maozi.badge_provider(name, fn)` — render per-file pane badges
- `maozi.set_status(id, text, color)` / `maozi.clear_status(id)` — show custom statusbar pills
- `maozi.register_command(name, { desc = "..." }, fn)` — expose Lua commands bindable in `keymap.toml` via `run = "maozi:lua <name>"`

---

## Workspace Architecture

The Cargo workspace enforces a strict acyclic downward dependency graph (no UI dependencies in lower crates):

- **`maozi`** (`src/`): Desktop application shell (`main.rs`, `demo.rs`, `state/`, `app/`, `ui/`)
- **`maozi-keymap`**: Action catalog, chord matching, `YaziPlus`/`StrictYazi` presets, TOML persistence
- **`maozi-theme`**: Color tokens, Yazi flavor/theme parsing, overlay theme manager
- **`maozi-preview`**: Async preview dispatcher, search (`fd`/`rg`/Rust), syntax tokenization, SHA-256
- **`maozi-quicklook`**: Embeddable Quick Look modal + standalone `maozi-ql` binary
- **`maozi-yazi`**: Headless PTY `Session`, `ya exec` `Client`, Lua bridge, FS operations, `UndoStack`
- **`maozi-yazi-config`**: Yazi + Maozi TOML overlay parser, rule/opener/plugin resolver
- **`maozi-platform`**: Cross-platform OS FFI, tool discovery, launchers, MIME sniffing, ZIP/archives, OS Trash, media/PDF/Office/font helpers

See [AGENTS.md](AGENTS.md) for detailed module boundaries and extension guidelines.

---

## Verification & Tests

```sh
cargo check --workspace --locked
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
```

> **Note:** `maozi-yazi`'s live `session::tests` integration suite spawns real `yazi` and `ya` processes in a temporary directory and requires Unix domain socket permissions (if running inside a restricted sandbox, run with `-- --skip session::tests` and execute `cargo test -p maozi-yazi --locked session::tests` with socket access).

---

## License

Licensed under the [MIT License](LICENSE).
