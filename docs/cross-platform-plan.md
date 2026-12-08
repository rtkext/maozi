# Cross-Platform System Transition Layer Plan (`macOS` / `Linux` / `Windows`)

Architectural roadmap for isolating OS-specific behavior, external CLI tools, filesystem/trash semantics, and desktop integrations behind `crates/glaza-platform` so the UI (`src/`, `crates/glaza-quicklook`) and core crates (`crates/glaza-yazi`, `crates/glaza-yazi-config`, `crates/glaza-preview`, `crates/glaza-keymap`, `crates/glaza-theme`) stay platform-agnostic.

---

## Target Layering

```text
egui core        : src/, crates/glaza-quicklook
                        │
                        ▼
internal core    : crates/glaza-yazi, crates/glaza-yazi-config,
                   crates/glaza-preview, crates/glaza-keymap, crates/glaza-theme
                        │
                        ▼
transition layer : crates/glaza-platform  ──►  {macos, linux, windows} backends + ToolResolver
```

### Architectural Invariants

1. Zero `#[cfg(target_os)]` and zero direct `std::process::Command` / `tokio::process::Command` spawns in `internal core` crates (`glaza-yazi`, `glaza-yazi-config`, `glaza-preview`, `glaza-keymap`, `glaza-theme`).
2. Zero hardcoded POSIX-only paths (`"/tmp"`, `"/"`, `"~/.config"`, `"/opt/homebrew/bin"`) or POSIX shell quoting outside `glaza-platform`.
3. `glaza-platform` remains at the bottom of the Cargo workspace DAG (`AGENTS.md` §1) with zero dependencies on upper crates or `egui`. User tool overrides (`[tools]` in `config.toml`) are passed downward as plain data (`ToolOverrides`).
4. Every wave keeps `--locked --offline` builds passing cleanly; any new `Cargo.lock` dependency additions are deferred until explicitly approved.

---

## Wave 1 — Foundation: `ToolResolver`, OS Paths/Shell Env, Timezone & Fonts (No new crates)

- [ ] **1.1 Unified `ToolResolver` (`crates/glaza-platform/src/tools.rs`)**
  - `ToolOverrides` map + `GLAZA_TOOL_<NAME>` env override -> `PATH` search respecting `EXE_SUFFIX`/`PATHEXT` (`.exe`, `.cmd`, `.bat` on Windows) -> OS standard install locations (Homebrew, `/usr/local/bin`, `/usr/bin`, `~/.local/bin`, `Program Files`, WinGet, Scoop).
  - Deduplicate `find_tool_bin` from `document.rs` and `media.rs`; route `ffmpeg`, `ffprobe`, `pdftoppm`, `rsvg-convert`, `unzip`, `zipinfo`, `tar`, `7zz`/`7z`, `file`, `zoxide`, `fd`, `rg`, `yazi`, `ya` through `tools::find_tool`.
- [ ] **1.2 Unified OS Paths & Shell (`crates/glaza-platform/src/env.rs`)**
  - `user_home_dir()`, `user_config_base_dir()`, `glaza_config_dir()`, `yazi_config_dir()` (XDG on Unix; `%APPDATA%` + `%USERPROFILE%` on Windows).
  - `yazi_socket_temp_root()` (short `/tmp` root on Unix for `AF_UNIX` path-length limits, `std::env::temp_dir()` on Windows).
  - `default_root_dir()`, `expand_home_path()`, `shell_quote()`, `run_shell_command()` (POSIX `sh -c` vs Windows `pwsh`/`cmd`).
- [ ] **1.3 Remove Platform Leaks from `internal core` & App Shell**
  - Add `[tools]` override map to `GlazaConfig` (`glaza-yazi-config`).
  - Connect `glaza-yazi-config` -> `glaza-platform` (keeping acyclic DAG) so `discover_*_config_dir` and `expand_yazi_command` delegate to `glaza_platform::env`.
  - Migrate `glaza-yazi/src/session.rs` (`find_binaries`, `tempdir_in`) and `glaza-preview/src/search.rs` (`fd`, `rg`) to `glaza-platform`.
  - Replace hardcoded `"/"` / `"~/.config"` fallbacks in `src/app/{commands,yazi_bridge}.rs` with `glaza_platform::env`.
- [ ] **1.4 Non-macOS Metadata Timezone & Font Discovery**
  - Implement `local_gmt_offset_secs` for Linux/Unix (`localtime_r` `tm_gmtoff`) and Windows (`GetTimeZoneInformation`) instead of returning UTC `0`.
  - Extend `crates/glaza-platform/src/fonts.rs` with Windows font directories (`%WINDIR%\Fonts`, `%LOCALAPPDATA%\Microsoft\Windows\Fonts`) and cross-platform home expansion.

---

## Wave 2 — OS Integration Parity: Trash/Undo & `DesktopBridge`

- [ ] **2.1 `TrashBackend` (`crates/glaza-platform/src/trash/`) & `glaza-yazi` Undo Abstraction**
  - Replace `trash_directory()` + `(dev, ino)`-only matching in `glaza-yazi/src/{undo,client}.rs` with a platform `TrashRecord` contract:
    - macOS: `/usr/bin/trash` / Finder + `~/.Trash` `(dev, ino)` restore.
    - Linux: XDG Trash (`$XDG_DATA_HOME/Trash/files` + `info/*.trashinfo` cleanup on restore).
    - Windows: Win32 `IFileOperation` / Recycle Bin or staging restore adapter + `GetFileInformationByHandle` identity.
  - Update `third-party/yazi-plugins/{native-trash,restore}.yazi/main.lua` to eliminate BSD-only `stat -f` on Linux (`stat -c` + `.trashinfo`) and support Windows trash fallback for standalone Yazi CLI.
- [ ] **2.2 `DesktopBridge` (`crates/glaza-platform/src/desktop/`)**
  - `open_default` & `reveal_path`: macOS `open`/`open -R`, Linux `xdg-open` + D-Bus `org.freedesktop.FileManager1.ShowItems`, Windows `ShellExecuteW`/`explorer /select,`.
  - `list_applications_for_path` & `default_app_for_path`: Linux `.desktop` + `mimeapps.list`, Windows Registry `OpenWithProgids`/`AssocQueryString`.
  - `open_shell_in_terminal`: direct Linux launcher support (`wezterm`, `alacritty`, `kitty`, `ghostty`, `gnome-terminal`, `konsole`, `x-terminal-emulator`) and Windows (`wt.exe`, `wezterm`, `alacritty`, `pwsh`, `cmd`).
  - Gate `qlmanage -p` UI hints strictly behind `cfg!(target_os = "macos")`.

---

## Wave 3 — Rich Previews & Archives Without macOS Dependencies

- [ ] **3.1 PDF Provider Chain (`crates/glaza-platform/src/docs/pdf.rs`)**
  - `CoreGraphics` (macOS) -> `pdfinfo` + `pdftoppm` (`page_count`, metadata, and temp-file backing for `render_pdf_page_rgba_from_bytes`), optionally `pdfium-render` once approved.
- [ ] **3.2 Office Provider Chain (`crates/glaza-platform/src/docs/office.rs`)**
  - `textutil` + `CoreText` PDF (macOS) -> `soffice --headless --convert-to pdf` via `ToolResolver` (Linux/Windows) -> pure-Rust ZIP/OOXML text fallback (removing external `unzip` CLI dependency).
- [ ] **3.3 Archive & File-Inspection Fallbacks (`archive.rs`, `shell.rs`)**
  - Pure-Rust `.zip`/`.tar.gz` listing & extraction (or `zip` crate upon dependency approval) so Windows does not depend on external `unzip`/`zipinfo`.

---

## Verification Targets

- Primary host verification: `cargo check --workspace --locked`, `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo test --workspace --locked`.
- Architectural check: verify no `#[cfg(target_os)]` or direct `Command::new` remains inside `internal core` crates (`glaza-yazi`, `glaza-yazi-config`, `glaza-preview`, `glaza-keymap`, `glaza-theme`).
- Cross-target compile verification (CI / installed target sysroots): `x86_64-unknown-linux-gnu` and `x86_64-pc-windows-msvc` / `x86_64-pc-windows-gnu`.
