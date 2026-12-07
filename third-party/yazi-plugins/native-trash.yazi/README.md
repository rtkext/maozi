# native-trash.yazi

Moves selected or hovered entries to the OS Trash using platform-native tools instead of Yazi's built-in Rust mover:

- **macOS (`auto` / `trash`)**: uses Apple's native `/usr/bin/trash -s`, falling back to Finder AppleScript (`osascript`) on older macOS releases.
- **macOS (`finder`)**: sends items directly to Finder via `/usr/bin/osascript` (`tell application "Finder" to delete ...`), enabling Finder's **Put Back** metadata and system Trash sound.
- **Linux (`gio` / `auto`)**: tries `gio trash`, then `trash-put` (`trash-cli`), then `kioclient5`.

Deleted paths are also appended to `~/.local/state/yazi/trash_log.tsv` so both Glaza `Cmd+Z` and `restore.yazi` (`R`) can restore them.

## Configuration (optional)

In `~/.config/yazi/init.lua`:

```lua
require("native-trash"):setup({ backend = "finder" }) -- "auto" | "trash" | "finder" | "gio"
```

Or pass an argument in `keymap.toml`:

```toml
[[mgr.prepend_keymap]]
on   = "d"
run  = "plugin native-trash -- --backend=finder"
desc = "Move to macOS Finder Trash"
```
