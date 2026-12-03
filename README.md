# Glaza

Native desktop GUI wrapper over Yazi 26.9.1 built with `eframe` / `egui`.
It runs an isolated Yazi instance in a hidden pseudo-terminal and drives tabs,
navigation, sorting, selection, yanking/pasting, Trash/delete, and Undo through
`ya exec` while rendering a native GPU-accelerated interface with zero browser wrapper.

## Run on macOS

Install the Rust toolchain, Xcode Command Line Tools, and matching `yazi` and
`ya` version **26.9.1** in the same directory on `PATH`.

```sh
cargo run --locked
```

Glaza starts in the working directory. To start elsewhere, append `-- /path`
to the command.

### Third-Party Yazi Plugins & Lua API (`_G.glaza`)

Glaza dynamically discovers `*.yazi` plugins on disk (checking `$GLAZA_PLUGINS_DIR`, `<exe>/third-party/yazi-plugins`, and `third-party/yazi-plugins/` with optional `glaza.toml` + `init_snippet.lua`, zero Rust hardcoding) and lets you install them into `~/.config/yazi` from **Settings → Plugins** or the CLI:

```sh
cargo run --locked -- --list-bundled-plugins
cargo run --locked -- --install-plugin restore
```

In `~/.config/yazi/init.lua` or Yazi Lua plugins, `_G.glaza` exposes GUI-aware extensions (`glaza.is_gui == true`):

- `glaza.notify(title, content, level)` / `ya.notify { ... }` — push notifications into Glaza's toast bar
- `glaza.set_badge(path, text, color)` / `glaza.badge_provider(name, fn)` — render per-file badges in panes
- `glaza.set_status(id, text, color)` / `glaza.clear_status(id)` — show custom statusbar pills
- `glaza.register_command(name, { desc = "..." }, fn)` — expose Lua commands in **Settings → Plugins** and bind them in `keymap.toml` with `run = "glaza:lua <name>"`

## Features

- **Single & Split Pane with shared preview**:
  - Single mode: 3-column Miller layout (`Parent` | `Current` | `Preview`) with draggable splitters.
  - Split mode (`Cmd+\` horizontal / `Cmd+Shift+\` vertical): two independent file panes side-by-side or stacked (`Tab` to switch focus, `F6` to copy selected to the other pane) sharing one live Preview pane on the right that tracks the focused pane. Toggle the Preview pane via the `Preview` button or `Cmd+P`.
- **Yazi tabs**: Create (`t`), switch (`1`–`9`, `[`, `]`), and close (`w`) tabs backed by Yazi's tab state.
- **Navigation & filtering**: Click breadcrumbs or press `Cmd+L` to jump to a path, filter in real time (`/` or `f`), or run deep filename/content search (`S` / `Cmd+Shift+F`).
- **Native previews, Metadata & Quick Look**: Virtualized directory listings, syntax-highlighted text/code with line numbers, fast downscaled GPU image textures with a bounded LRU cache, archive entry lists with in-place extraction on double-click/Enter (undoable with `Cmd+Z`), a bottom `FILE`/`FOLDER` metadata inspector (`KIND`, `SIZE`, `CREATED`, `MODIFIED`, `PATH`, `PERMS`, `OPENS WITH`, `CHECKSUM`), and macOS Quick Look toggle via `Shift+Space` (`qlmanage -p`).
- **File operations & Undo**: Multi-select (`Space`, `v`), copy/cut/paste (`y`/`x`/`p`/`P`), create (`a`), rename (`r`), instant move to Trash (`d`, `Delete`, `Backspace`, `Cmd+Backspace`), universal Undo (`Cmd+Z` / `Ctrl+Z` for Trash, rename, create, copy/move), permanent delete (`D`, `Shift+Delete`, `Shift+Backspace`), Open with default app, and Reveal in Finder.
- **Yazi-First Config + Terminal-Styled Settings (`⚙` / `Cmd+,` / `F1`)**: Respects `~/.config/yazi/{yazi.toml, keymap.toml, theme.toml, flavors, init.lua, package.toml, plugins/}` as the base layer and adds optional TOML overlays in `~/.config/glaza/{config.toml, keymap.toml, theme.toml}` (never mutating Yazi's files). Includes a terminal-styled configuration modal for General (`[mgr]`/`[preview]`), Appearance (themes, Yazi flavors, fonts), Keybindings (`Yazi + GUI Extras` or `Strict Yazi Defaults`, live chord rebinding), Plugins (`entry` runner, `peek`/`spot`/`fetch` plugin bridges, per-plugin Glaza disable toggles), and Config Files inspection.

## Tests

```sh
cargo test --locked
```

Unit tests cover keymap matching/presets/TOML export, snapshot deserialization,
file/folder creation and rename validation, paste conflict detection, inode-based
trash matching, and preview generation. The Yazi smoke test uses the installed
`yazi`/`ya` binaries in a temporary directory and requires Unix domain socket access.
