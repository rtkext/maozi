# restore.yazi

Finder-like LIFO Trash restore plugin for Yazi 26+ and Glaza (macOS `~/.Trash` + XDG Trash fallback).

## How it works

1. `init_snippet.lua` subscribes to Yazi's `ps.sub("trash", ...)` DDS event and appends `(batch, timestamp, original_path)` entries to `~/.local/state/yazi/trash_log.tsv`.
2. Triggering `plugin restore` pops the latest trashed batch, locates the trashed item in `~/.Trash` (handling macOS collision suffixes), moves it back to its original path, and calls `refresh` + `reveal`.

## Installation

Install via Glaza CLI or `Settings -> Plugins -> Bundled Plugins`:

```sh
glaza --install-plugin restore
```

Or bind manually in `~/.config/yazi/keymap.toml`:

```toml
[[mgr.prepend_keymap]]
on   = "R"
run  = "plugin restore"
desc = "Restore last trashed file"
```
