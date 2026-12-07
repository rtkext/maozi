pub mod modal;
pub mod pane;
pub mod preview_cache;
pub mod tasks;

use glaza_preview::{FileMetadata, PreviewData, SearchResult};
use glaza_yazi::{PluginBridgeOutput, Session, Snapshot};
use std::time::Instant;

pub(crate) use modal::{
    ConfigEditorState, ContextTarget, CustomRuleDraft, ModalState, QuickLookState, SearchMode,
    SettingsTab, SpotModalState,
};
pub(crate) use pane::{HistoryOp, SplitMode, WorkspaceState};
pub(crate) use preview_cache::{CachedPreview, PreviewController, PreviewState};
pub(crate) use tasks::{TaskRegistry, TaskStatus};

pub(crate) enum AppEvent {
    SessionStarted {
        result: Result<Session, String>,
    },
    Snapshot {
        pane_id: usize,
        nav_seq: u64,
        yank_seq: u64,
        history: HistoryOp,
        result: Box<Result<Snapshot, String>>,
    },
    PreviewLoaded {
        seq: u64,
        path: String,
        mtime: Option<f64>,
        show_hidden: bool,
        result: Box<Result<PreviewData, String>>,
    },
    PreviewMetadataLoaded {
        path: String,
        mtime: Option<f64>,
        show_hidden: bool,
        metadata: FileMetadata,
    },
    SearchResults {
        seq: u64,
        result: Result<Vec<SearchResult>, String>,
    },
    ShellFinished {
        task_id: u64,
        interactive: bool,
        result: Result<(i32, String), String>,
    },
    ZoxideLoaded {
        result: Result<Vec<String>, String>,
    },
    FzfLoaded {
        result: Result<Vec<SearchResult>, String>,
    },
    SpotPluginLoaded {
        path: String,
        plugin: String,
        result: Result<PluginBridgeOutput, String>,
    },
    QuickLookLoaded {
        seq: u64,
        path: String,
        fallback_bytes: u64,
        result: Box<Result<PreviewData, String>>,
    },
    QuickLookPdfPageLoaded {
        seq: u64,
        path: String,
        page: usize,
        result: Box<Result<PreviewData, String>>,
    },
    Toast {
        text: String,
        is_error: bool,
    },
}

#[derive(Default)]
pub(crate) struct NavInputState {
    pub editing_path: bool,
    pub path_input: String,
    pub request_path_focus: bool,
    pub request_filter_focus: bool,
    pub last_find_query: String,
    pub last_find_prev: bool,
}

pub(crate) struct ToastMessage {
    pub text: String,
    pub is_error: bool,
    pub expires: Instant,
}
