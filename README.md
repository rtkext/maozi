# Maozi

Native GPU-accelerated desktop GUI wrapper over [Yazi](https://yazi-rs.github.io/) (`>= 26.9.1`) built in Rust with `eframe` / `egui`.

Maozi runs an isolated headless Yazi instance in a hidden pseudo-terminal and drives tabs, navigation, sorting, selection, yanking/pasting, Trash/delete, plugins, and Undo through `ya exec` with zero browser wrapper.

> **Naming note:** The repository has been moved to **Maozi**, while the Cargo packages, binaries (`glaza`, `glaza-ql`), environment prefixes (`GLAZA_*`), Lua global (`_G.glaza`), and overlay config directory (`~/.config/glaza/`) currently keep the `glaza` identifiers.

---

## Features

- **Yazi-Backed Core & Split Panes**
  - **Single mode:** 3-column Miller layout (`Parent` | `Current` | `Preview`) with draggable splitters.
  - **Split mode** (`Cmd+\` horizontal / `Cmd+Shift+\` vertical): two independent file panes side-by-side or stacked (`Tab` to switch focus, `F6` to copy selection to the sibling pane) sharing a live preview pane.
  - **Tabs & Navigation:** Yazi-backed tabs (`t`, `1`–`9`, `[`, `]`, `w`), clickable breadcrumbs / path bar (`Cmd+L`), real-time filtering (`/` or `f`), deep filename/content search (`S` / `Cmd+Shift+F`), and Zoxide jump.
- **Native Preview & Standalone Quick Look (`glaza-quicklook` / `glaza-ql`)**
  - **Text & Code:** Syntax-highlighted previews with line numbers, inline text editor in Quick Look, and SHA-256 + file/folder metadata inspector.
  - **Documents:** Multi-page PDF rendering (`CoreGraphics` on macOS, `pdftoppm` / `pdfinfo` fallback elsewhere) and Office previews (`docx`, `xlsx`, `pptx`, `odt`, `ods`, `odp`, `rtf` via built-in XML/RTF extraction and optional LibreOffice pagination).
  - **Media & Binaries:** GPU-scaled image textures (with bounded LRU cache), SVG rendering, RAW/HEIC/disk-image inspection, hex dump viewer for binaries, and video/audio playback (`ffmpeg`/`ffprobe` + `cpal`).
  - **Archives:** Archive entry inspection and undoable in-place extraction (`zip`, `tar`, `7z`, with built-in pure-Rust ZIP reader fallback).
- **File Operations & Universal Undo**
  - Multi-select (`Space`, `v`), copy/cut/paste (`y`/`x`/`p`/`P`) with conflict detection, create (`a`), rename (`r`), Trash (`d` / `Delete` / `Backspace`), permanent delete (`D`), and Undo (`Cmd+Z` / `Ctrl+Z`) backed by inode/file-identity matching across OS Trash backends (macOS, XDG Trash with `.trashinfo` cleanup, Windows).
- **Yazi-First Configuration & Settings UI**
  - Reads `~/.config/yazi/` untouched as the base layer and stores non-destructive overlays in `~/.config/glaza/{config.toml, keymap.toml, theme.toml}`.
  - Includes a terminal-styled Settings modal (`Cmd+,` / `F1` / `⚙`) for General (`[mgr]`/`[preview]`/`[tools]`), Appearance (themes, Yazi flavors, validated font picker, configurable toolbar styles and SVG icons), Keybindings (`Yazi + GUI Extras` or `Strict Yazi Defaults` with live chord capture), Plugins, and Config inspection.
- **Cross-Platform Platform Abstraction (`glaza-platform`)**
  - Isolates macOS, Linux, and Windows integrations (file launchers, terminal plans, OS Trash, MIME/magic detection, font discovery, archive/media helpers, and external CLI overrides).

---

## Requirements

### Required
- **Rust toolchain** (Cargo workspace using **Rust edition 2024**)
- **`yazi` and `ya`** (`>= 26.9.1`) installed and resolvable on `PATH` (or via `[tools]` overrides / `GLAZA_TOOL_YAZI` & `GLAZA_TOOL_YA`)
- On macOS: Xcode Command Line Tools (`CoreFoundation`, `CoreServices`, `CoreGraphics`, `ImageIO` frameworks)

### Optional CLI Tools
Maozi discovers optional binaries via `GLAZA_TOOL_<NAME>`, `[tools]` in `~/.config/glaza/config.toml`, `PATH`, and OS standard locations, falling back to built-in Rust or native OS handlers where supported:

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
cargo run --locked -p glaza-quicklook --bin glaza-ql -- /path/to/file
```

### CLI Options (`glaza`)

```text
glaza [OPTIONS] [DIR]

OPTIONS:
  --cwd-file <PATH>            Write last active directory on quit
  --list-bundled-plugins       List third-party Yazi plugins bundled with Maozi
  --install-plugin <NAME|all>  Install a bundled plugin into Yazi config
  --install-plugins            Install all bundled plugins into Yazi config
  --no-keymap                  Do not add default binding to keymap.toml
  -h, --help                   Show this help message
```

---

## Configuration & Lua Extensions

### Config Paths
- **Base Yazi config:** `$YAZI_CONFIG_HOME` or `~/.config/yazi/` (`%APPDATA%\yazi\config` on Windows)
- **Glaza overlay:** `$GLAZA_CONFIG_HOME` or `~/.config/glaza/{config.toml, keymap.toml, theme.toml}` (`%APPDATA%\glaza` on Windows)
- **Tool path overrides:** Set `[tools]` in `~/.config/glaza/config.toml` or export `GLAZA_TOOL_<TOOL_NAME>` (e.g., `GLAZA_TOOL_FFMPEG`, `GLAZA_TOOL_YAZI`).

### Third-Party Yazi Plugins & `_G.glaza` Lua API
Bundled plugins (`third-party/yazi-plugins/`: `restore`, `native-trash`) or external `*.yazi` plugins under `$GLAZA_PLUGINS_DIR` can be inspected and installed via **Settings → Plugins** or CLI:

```sh
cargo run --locked -- --list-bundled-plugins
cargo run --locked -- --install-plugin restore
```

Inside `~/.config/yazi/init.lua` and Yazi plugins, `_G.glaza` provides GUI integration (`glaza.is_gui == true`):

- `glaza.notify(title, content, level)` / `ya.notify { ... }` — push toast notifications
- `glaza.set_badge(path, text, color)` / `glaza.badge_provider(name, fn)` — render per-file pane badges
- `glaza.set_status(id, text, color)` / `glaza.clear_status(id)` — show custom statusbar pills
- `glaza.register_command(name, { desc = "..." }, fn)` — expose Lua commands bindable in `keymap.toml` via `run = "glaza:lua <name>"`

---

## Workspace Architecture

The Cargo workspace enforces a strict acyclic downward dependency graph (no UI dependencies in lower crates):

- **`glaza`** (`src/`): Desktop application shell (`main.rs`, `state/`, `app/`, `ui/`)
- **`glaza-keymap`**: Action catalog, chord matching, `YaziPlus`/`StrictYazi` presets, TOML persistence
- **`glaza-theme`**: Color tokens, Yazi flavor/theme parsing, overlay theme manager
- **`glaza-preview`**: Async preview dispatcher, search (`fd`/`rg`/Rust), syntax tokenization, SHA-256
- **`glaza-quicklook`**: Embeddable Quick Look modal + standalone `glaza-ql` binary
- **`glaza-yazi`**: Headless PTY `Session`, `ya exec` `Client`, Lua bridge, FS operations, `UndoStack`
- **`glaza-yazi-config`**: Yazi + Glaza TOML overlay parser, rule/opener/plugin resolver
- **`glaza-platform`**: Cross-platform OS FFI, tool discovery, launchers, MIME sniffing, ZIP/archives, OS Trash, media/PDF/Office/font helpers

See [AGENTS.md](AGENTS.md) for detailed module boundaries and extension guidelines.

---

## Verification & Tests

```sh
cargo check --workspace --locked
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
```

> **Note:** `glaza-yazi`'s live `session::tests` integration suite spawns real `yazi` and `ya` processes in a temporary directory and requires Unix domain socket permissions (if running inside a restricted sandbox, run with `-- --skip session::tests` and execute `cargo test -p glaza-yazi --locked session::tests` with socket access).

---

## License

Licensed under the [MIT License](LICENSE).
