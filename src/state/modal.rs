use eframe::egui::Pos2;
use maozi_keymap::ActionId;
use maozi_preview::{FileMetadata, SearchResult};
use maozi_yazi::Entry;
use maozi_yazi_config::OpenerRule;
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SearchMode {
    Name,
    Content,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SettingsTab {
    General,
    Appearance,
    Toolbar,
    Keybindings,
    Plugins,
    ConfigFiles,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct CustomRuleDraft {
    pub key: String,
    pub run: String,
    pub desc: String,
}

pub(crate) struct SpotModalState {
    pub entry: Entry,
    pub meta: Option<FileMetadata>,
    pub plugin_name: Option<String>,
    pub plugin_rows: Vec<(String, String)>,
    pub plugin_lines: Vec<String>,
    pub spot_loading: bool,
}

pub(crate) struct ConfigEditorState {
    pub title: String,
    pub path: Option<PathBuf>,
    pub content: String,
    pub original: String,
    pub is_toml: bool,
    pub needs_session_restart: bool,
    pub error: Option<String>,
}

#[derive(Debug, Clone)]
pub(crate) struct ContextTarget {
    pub pane_id: usize,
    pub entry: Option<Entry>,
    pub pos: Pos2,
}

pub(crate) enum ModalState {
    Create {
        input: String,
        focus_requested: bool,
    },
    Rename {
        from: String,
        orig_name: String,
        is_dir: bool,
        input: String,
        focus_requested: bool,
    },
    BulkRename {
        items: Vec<(String, String, String)>,
        focus_requested: bool,
    },
    DeletePermanent {
        targets: Vec<String>,
    },
    OverwritePaste {
        conflicts: Vec<String>,
        copy_to_other_pane: bool,
        dst_pane: usize,
    },
    Find {
        query: String,
        previous: bool,
        focus_requested: bool,
    },
    OpenWith {
        path: String,
        name: String,
        openers: Vec<(String, OpenerRule)>,
        apps: Vec<(String, PathBuf)>,
        custom_cmd: String,
        focus_requested: bool,
    },
    Shell {
        cmd: String,
        interactive: bool,
        running: bool,
        exit_code: Option<i32>,
        output: Option<String>,
        focus_requested: bool,
    },
    Zoxide {
        filter: String,
        entries: Vec<String>,
        loading: bool,
        error: Option<String>,
        selected_idx: usize,
        focus_requested: bool,
    },
    Fzf {
        query: String,
        entries: Vec<SearchResult>,
        loading: bool,
        error: Option<String>,
        selected_idx: usize,
        focus_requested: bool,
    },
    Spot(Box<SpotModalState>),
    Tasks,
    Search {
        query: String,
        mode: SearchMode,
        searching: bool,
        results: Vec<SearchResult>,
        error: Option<String>,
        seq: u64,
        focus_requested: bool,
    },
    Settings {
        tab: SettingsTab,
        filter: String,
        capturing: Option<ActionId>,
        recorded: Vec<String>,
        editor: Option<ConfigEditorState>,
        plugin_args: String,
        write_to_yazi: bool,
        custom_rule: CustomRuleDraft,
    },
}
