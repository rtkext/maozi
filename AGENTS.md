# Maozi Architecture & Engineering Guide

Native desktop GUI wrapper over Yazi (`eframe` / `egui`), structured as a **Cargo workspace** with strict dependency boundaries between domain/infrastructure crates and the application/UI shell.

---

## 1. Workspace Layout & Dependency Rule

Dependencies flow strictly downward (acyclic DAG). Lower crates must never depend on `egui`, `eframe`, or upper orchestration layers:

```text
                  ┌──────────────────────────────────────┐
                  │         maozi (root bin crate)       │  src/{main.rs, state/, app/, ui/}
                  └───┬──────────┬──────────┬────────┬───┘
                      │          │          │        │
            ┌─────────▼──┐ ┌─────▼──────┐ ┌─▼──────┐ │
            │maozi-keymap│ │maozi-theme │ │maozi-  │ │
            └─────┬──────┘ └─────┬──────┘ │preview │ │
                  │              │        └───┬────┘ │
                  ▼              ▼            │      ▼
            ┌─────────────────────────┐       │  ┌───────────┐
            │   maozi-yazi-config     │       │  │maozi-yazi │
            └────────────┬────────────┘       │  └─────┬─────┘
                         │                    ▼        ▼
                         └──────────────►┌────────────────────┐
                                         │   maozi-platform   │
                                         └────────────────────┘
```

### Workspace Crates

1. **`crates/maozi-platform`** — *OS, external binaries, archives, trash, and FFI*
   - Owns all platform-specific FFI (`CoreFoundation` / `CoreServices` on macOS, Win32 APIs on Windows), `#[cfg(target_os = ...)]` branches, tool discovery/overrides (`tools.rs`), cross-platform env/path helpers (`env.rs`), app/desktop/terminal launchers (`launch.rs`, `apps.rs`), MIME extension/magic sniffing (`mime.rs`), pure-Rust ZIP & archive extraction (`zip_reader.rs`, `archive.rs`), OS Trash (`TrashBackend`, XDG/macOS/Windows trash matching & restore), and file metadata/identity (`fs_meta.rs`).
   - **Rule**: No UI types, no Yazi protocol knowledge. Any new OS-specific behavior or `unsafe` FFI belongs here behind a safe cross-platform function.

2. **`crates/maozi-yazi-config`** — *Yazi configuration parser and Maozi TOML overlay*
   - Parses `~/.config/yazi/` (`yazi.toml`, `keymap.toml`, `package.toml`, `plugins/*.yazi`, `init.lua`) and Maozi's additive TOML overlay (`~/.config/maozi/{config.toml, keymap.toml}` including `[tools]` overrides), renders runtime `yazi.toml`, resolves `[open]`/`[opener]` and `[plugin]` rules, parses Yazi `<C-...>` key tokens, and expands `%h`/`%s`/`%d`/`$@` placeholders (delegating home/config dir lookup to `maozi-platform`).
   - **Rule**: `serde` + `toml` + directory inspection + `maozi-platform` path helpers only; no process spawning, no UI dependencies.

3. **`crates/maozi-yazi`** — *Yazi backend adapter, plugin bridge, filesystem mutations, and Undo engine*
   - Manages the hidden PTY `Session` (mounting enabled Yazi plugins, `init.lua`, `package.toml`, and `maozi-bridge.yazi`), `ya exec` `Client`, Lua snapshot query (`src/snapshot.lua`) + plugin preview/spot bridge (`src/bridge.lua`), `Snapshot`/`Action` DTOs, direct disk `create`/`rename`/conflict checks, and the `UndoStack` (backend-aware OS Trash delete & restore via `maozi_platform::TrashBackend`, rename rollback, copy/move undo).
   - **Rule**: Communicates with OS utilities (e.g. archive extraction, `file_identity`, `TrashBackend`, `symlink_path`) exclusively through `maozi-platform` — never import `maozi-preview` or `egui` here.

4. **`crates/maozi-keymap`** — *Action catalog and chord keymap engine*
   - Defines `ActionId`, `ACTION_DEFS`, `KeymapStore` (`YaziPlus` vs `StrictYazi`), multi-key chord prefix matching, Yazi `keymap.toml` base + `~/.config/maozi/keymap.toml` overlay persistence, and Yazi `keymap.toml` export.
   - **Rule**: Zero `egui` or `tokio` dependencies. UI translates `egui::Event` into combo strings and feeds them to `KeymapStore`.

5. **`crates/maozi-theme`** — *Color tokens, presets, and Yazi flavor/theme parser*
   - Defines `RgbaColor`, `SyntaxPalette`, `MaoziTheme` (`kaku_oled`, `kaku_light`), Yazi `flavor.toml`/`theme.toml` resolution, `~/.config/maozi/theme.toml` overrides, and `ThemeManager`.
   - **Rule**: Pure `RgbaColor` data and persistence; zero `egui`/`epaint` dependencies. Mapping to `egui::Color32` and font loading happen in `src/ui/theme_bridge.rs`.

6. **`crates/maozi-preview`** — *Content previewers, metadata, search, and syntax tokenization*
   - Async `read_preview` dispatcher with atomic sequence cancellation and modular handlers (`directory`, `image`, `text`, `binary`), `read_metadata` + SHA-256 (`sha256.rs`), `search_files` (`fd`/`rg` + Rust walk fallbacks), and `highlight` (`TokenKind` + byte-range spans).
   - **Rule**: Zero `egui` dependencies. `highlight_line` emits `LineHighlight { display_text, spans }`; `egui::text::LayoutJob` construction lives in `src/ui/theme_bridge.rs`.

---

## 2. Root Application Structure (`src/`)

The root binary crate `maozi` is divided into three clear layers:

- **`src/main.rs`** — CLI argument parsing (`--cwd-file`, startup path), Tokio multi-thread runtime setup, and `eframe::run_native`.
- **`src/state/`** — Pure state containers with no `egui` rendering or Tokio spawns:
  - `mod.rs`: `AppEvent`, `NavInputState`, `ToastMessage`
  - `pane.rs`: `PaneState`, `WorkspaceState`, `SplitMode`, `HistoryOp`
  - `preview_cache.rs`: `PreviewState`, `CachedPreview`, `PreviewController` (bounded LRU cache)
  - `tasks.rs`: `TaskRecord`, `TaskStatus`, `TaskRegistry`
  - `modal.rs`: `ModalState`, `SearchMode`, `SettingsTab`, `SpotModalState`, `ContextTarget`
- **`src/app/`** — Application orchestration, async runtime bridge, and input/command dispatch:
  - `mod.rs`: `MaoziApp` composition, `eframe::App` entry point, theme/toast/quit helpers
  - `events.rs`: `poll_events`, `apply_snapshot`
  - `commands.rs`: `execute_action`, `execute_custom_yazi_runs`
  - `yazi_bridge.rs`: `spawn_yazi`, tab synchronization, split operations, paste/copy/undo, shell tasks, Quick Look
  - `preview_ctrl.rs`: debounce + async preview loading
  - `input.rs`: `handle_keyboard` + `egui::Event` to combo normalization
- **`src/ui/`** — Presentation layer (`eframe`/`egui` rendering):
  - `theme_bridge.rs`: `UiTheme`, `apply_to_egui`, font loading, `highlight_to_layout_job`
  - `format.rs` & `widgets.rs`: formatting helpers, `draw_pill`, `meta_row`, `paint_entry_icon`
  - `topbar.rs`, `toolbar.rs`, `statusbar.rs`, `workspace.rs`, `pane.rs`, `preview_pane.rs`, `context_menu.rs`, `which_key.rs`
  - `modals/`: split by modal domain (`mod.rs`, `file_ops.rs`, `search.rs`, `open_shell.rs`, `inspect.rs`, `settings.rs`)

---

## 3. Guidelines for Extending Maozi

- **Adding a new preview type**: Implement a handler module under `crates/maozi-preview/src/handlers/`, extend `PreviewData` in `model.rs`, wire it in `loader.rs`, and add rendering in `src/ui/preview_pane.rs` (plus `src/ui/modals/inspect.rs` for Quick Look modal if applicable).
- **Adding a new action / shortcut**: Add the variant and metadata to `ACTION_DEFS` in `crates/maozi-keymap/src/actions.rs`, map any Yazi `run` command in `crates/maozi-keymap/src/yazi_bridge.rs`, and handle execution in `src/app/commands.rs`.
- **Adding a new modal**: Add state to `src/state/modal.rs`, route title/sizing in `src/ui/modals/mod.rs`, and place the modal renderer in the matching `src/ui/modals/*.rs` file (or a new file if unrelated).
- **Adding OS-specific integrations**: Keep `#[cfg(target_os = ...)]` and external tool invocations inside `crates/maozi-platform`, exposing a small, documented safe API.
- **Avoid giant files & cross-layer leaks**: Keep domain crates free of `egui`, keep UI files focused on rendering/interaction, and do not introduce dependencies not present in `Cargo.lock` without verifying offline/locked builds.

---

## 4. Verification Commands

Run checks across the entire workspace:

```sh
cargo check --workspace --locked
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
```

> Note: `maozi-yazi`'s live integration test (`session::tests::navigates_in_yazi_and_reaps_the_session`) spawns real `yazi`/`ya` binaries and requires Unix domain socket access outside restricted sandboxes.


## 5. Version Control

Every change must be recorded (committed).

Example of a commit message: feat|bug|docs(component): Description of changes.
Example: feat(plugin-support): Expanded the plugin system.

Each commit should be atomic and small in scope: totaling around 300–400 lines of code.
