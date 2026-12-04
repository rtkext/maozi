use serde::{Deserialize, Serialize};

/// Metadata describing a single Yazi tab.
#[derive(Debug, Clone, Deserialize, Serialize, PartialEq, Eq)]
pub struct TabInfo {
    pub index: usize,
    pub name: String,
    pub cwd: String,
    pub active: bool,
}

/// Active directory display and sorting preferences reported by Yazi.
#[derive(Debug, Clone, Default, Deserialize, Serialize, PartialEq, Eq)]
pub struct Preferences {
    pub sort_by: String,
    #[serde(default)]
    pub sort_sensitive: bool,
    pub sort_reverse: bool,
    pub sort_dir_first: bool,
    #[serde(default)]
    pub sort_translit: bool,
    pub show_hidden: bool,
    pub linemode: String,
}

/// Yanked (copied or cut) file paths tracked by Yazi.
#[derive(Debug, Clone, Default, Deserialize, Serialize, PartialEq, Eq)]
pub struct YankedState {
    pub is_cut: bool,
    #[serde(default)]
    pub paths: Vec<String>,
}

/// Notification emitted by a Yazi plugin via `ya.notify`.
#[derive(Debug, Clone, Deserialize, Serialize, PartialEq, Eq)]
pub struct PluginNotice {
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub content: String,
    #[serde(default)]
    pub level: String,
}

/// Output captured from a Yazi `M:peek` or `M:spot` plugin via `glaza-bridge.yazi`.
#[derive(Debug, Clone, Default, Deserialize, Serialize, PartialEq, Eq)]
pub struct PluginBridgeOutput {
    #[serde(default)]
    pub lines: Vec<String>,
    #[serde(default)]
    pub rows: Vec<(String, String)>,
    #[serde(default)]
    pub fallback_code: bool,
    #[serde(default)]
    pub error: Option<String>,
}

/// Badge attached to a directory entry via `_G.glaza.set_badge` or `badge_provider`.
#[derive(Debug, Clone, Deserialize, Serialize, PartialEq, Eq)]
pub struct PluginBadge {
    pub text: String,
    #[serde(default)]
    pub color: Option<String>,
}

/// Statusbar item published via `_G.glaza.set_status`.
#[derive(Debug, Clone, Deserialize, Serialize, PartialEq, Eq)]
pub struct PluginStatusItem {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub color: Option<String>,
}

/// Custom Lua command registered via `_G.glaza.register_command`.
#[derive(Debug, Clone, Deserialize, Serialize, PartialEq, Eq)]
pub struct PluginCommandDef {
    pub name: String,
    #[serde(default)]
    pub desc: String,
    #[serde(default)]
    pub key: Option<String>,
}

/// Complete state snapshot of the active Yazi session.
#[derive(Debug, Clone, Default, Deserialize, Serialize)]
pub struct Snapshot {
    pub cwd: String,
    pub parent: Option<String>,
    #[serde(default)]
    pub cursor: usize,
    pub hovered: Option<String>,
    pub pref: Preferences,
    #[serde(default)]
    pub tabs: Vec<TabInfo>,
    #[serde(default)]
    pub files: Vec<Entry>,
    #[serde(default)]
    pub parent_files: Vec<ParentEntry>,
    #[serde(default)]
    pub selected: Vec<String>,
    pub yanked: YankedState,
    #[serde(default)]
    pub plugin_notices: Vec<PluginNotice>,
    #[serde(default)]
    pub plugin_statuses: Vec<PluginStatusItem>,
    #[serde(default)]
    pub plugin_commands: Vec<PluginCommandDef>,
    #[serde(default)]
    pub init_error: Option<String>,
    #[serde(default)]
    pub can_undo: bool,
    #[serde(default)]
    pub notice: Option<String>,
    #[serde(skip_serializing)]
    pub(crate) loaded: bool,
    #[serde(skip_serializing)]
    pub(crate) error: Option<String>,
}

/// A file or directory entry in the current working directory.
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct Entry {
    pub name: String,
    pub path: String,
    pub dir: bool,
    #[serde(default)]
    pub hidden: bool,
    #[serde(default)]
    pub link: bool,
    pub link_to: Option<String>,
    #[serde(default)]
    pub exec: bool,
    #[serde(default)]
    pub size: u64,
    pub mtime: Option<f64>,
    pub btime: Option<f64>,
    pub perm: Option<String>,
    #[serde(default)]
    pub owner: Option<String>,
    #[serde(default)]
    pub badge: Option<PluginBadge>,
}

/// A summarized entry from the parent directory listing.
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct ParentEntry {
    pub name: String,
    pub path: String,
    pub dir: bool,
    #[serde(default)]
    pub hidden: bool,
    #[serde(default)]
    pub link: bool,
}

/// High-level actions dispatched to the Yazi session.
#[derive(Debug, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Action {
    Cd { path: String },
    Enter,
    Leave,
    Refresh,
    Arrow { delta: isize },
    HoverIndex { index: usize },
    Top,
    Bottom,
    Hidden { mode: Option<String> },
    Sort {
        by: String,
        reverse: bool,
        dir_first: bool,
    },
    Linemode { mode: String },
    Toggle { state: Option<String> },
    ToggleAll { state: Option<String> },
    ClearSelect,
    Yank {
        cut: bool,
        #[serde(default)]
        paths: Vec<String>,
    },
    Unyank,
    Paste { force: bool },
    Remove { permanently: bool },
    TabCreate { path: Option<String> },
    TabSwitch { index: usize },
    TabClose { index: usize },
    Create { name: String },
    Rename { from: String, to_name: String },
    BulkRename { pairs: Vec<(String, String)> },
    SelectPaths { paths: Vec<String> },
    Plugin { name: String, args: Vec<String> },
    LuaCommand { name: String, args: Vec<String> },
    YaziExec { args: Vec<String> },
    Extract { path: String },
    Undo,
}

#[cfg(test)]
mod tests {
    use super::Snapshot;

    #[test]
    fn deserializes_rich_snapshot_json() {
        let raw = r#"{
            "cwd": "/tmp/demo",
            "parent": "/tmp",
            "cursor": 1,
            "hovered": "/tmp/demo/file.rs",
            "pref": {
                "sort_by": "natural",
                "sort_reverse": false,
                "sort_dir_first": true,
                "show_hidden": false,
                "linemode": "size"
            },
            "tabs": [
                { "index": 0, "name": "demo", "cwd": "/tmp/demo", "active": true }
            ],
            "files": [
                { "name": "dir", "path": "/tmp/demo/dir", "dir": true, "size": 0 },
                {
                    "name": "file.rs",
                    "path": "/tmp/demo/file.rs",
                    "dir": false,
                    "size": 42,
                    "perm": "-rw-r--r--",
                    "badge": { "text": "M", "color": "yellow" }
                }
            ],
            "plugin_statuses": [
                { "id": "git", "text": "main*", "color": "green" }
            ],
            "plugin_commands": [
                { "name": "hello", "desc": "Say hello", "key": "H" }
            ],
            "yanked": { "is_cut": false },
            "loaded": true
        }"#;
        let snap: Snapshot = serde_json::from_str(raw).unwrap();
        assert_eq!(snap.cursor, 1);
        assert_eq!(snap.tabs.len(), 1);
        assert_eq!(snap.files.len(), 2);
        assert_eq!(
            snap.files[1].badge.as_ref().map(|b| b.text.as_str()),
            Some("M")
        );
        assert_eq!(snap.plugin_statuses.len(), 1);
        assert_eq!(snap.plugin_commands.len(), 1);
        assert!(snap.selected.is_empty());
        assert!(snap.yanked.paths.is_empty());
        assert!(!snap.can_undo);
    }
}
