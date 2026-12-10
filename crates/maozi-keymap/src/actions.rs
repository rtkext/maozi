//! Keymap action definitions and default binding tables.

use serde::{Deserialize, Serialize};

/// Canonical identifier for every built-in Maozi keymap action.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ActionId {
    CursorDown,
    CursorUp,
    HalfPageUp,
    HalfPageDown,
    Leave,
    EnterOrOpen,
    EnterDir,
    OpenSelected,
    OpenInteractive,
    Top,
    Bottom,
    HistoryBack,
    HistoryForward,
    GoHome,
    GoConfig,
    GoDownloads,
    GoRoot,
    EditPath,
    QuickLook,
    PreviewDown,
    PreviewUp,
    SelectToggle,
    VisualMode,
    DeselectAll,
    SelectAll,
    SelectInvert,
    Yank,
    Cut,
    Unyank,
    Paste,
    PasteForce,
    Create,
    Rename,
    Trash,
    DeletePermanent,
    Undo,
    CopyPath,
    CopyDir,
    CopyName,
    CopyNameNoExt,
    ToggleHidden,
    FindNext,
    FindPrev,
    FindNextMatch,
    FindPrevMatch,
    Filter,
    Search,
    SearchContent,
    Zoxide,
    Fzf,
    SortMtime,
    SortMtimeRev,
    SortBtime,
    SortBtimeRev,
    SortExt,
    SortExtRev,
    SortAlpha,
    SortAlphaRev,
    SortNatural,
    SortNaturalRev,
    SortSize,
    SortSizeRev,
    LinemodeSize,
    LinemodePerms,
    LinemodeBtime,
    LinemodeMtime,
    LinemodeOwner,
    LinemodeNone,
    Refresh,
    ShellBg,
    ShellInteractive,
    TabNew,
    TabClose,
    TabPrev,
    TabNext,
    SplitToggle,
    SplitOrientation,
    SplitFocus,
    TogglePreview,
    CopyToOtherPane,
    Spot,
    TasksShow,
    Escape,
    Help,
    Quit,
    QuitNoCwd,
}

/// Static metadata and default bindings for an [`ActionId`].
#[derive(Debug, Clone, Copy)]
pub struct ActionDef {
    pub id: ActionId,
    pub category: &'static str,
    pub desc: &'static str,
    pub yazi_run: Option<&'static str>,
    pub defaults: &'static [&'static str],
    pub extra: bool,
    pub extra_keys: &'static [&'static str],
}

/// Built-in action definitions across all keymap categories.
pub const ACTION_DEFS: &[ActionDef] = &[
    // Navigation
    ActionDef { id: ActionId::CursorDown, category: "Navigation", desc: "Move cursor down", yazi_run: Some("arrow 1"), defaults: &["j", "ArrowDown"], extra: false, extra_keys: &[] },
    ActionDef { id: ActionId::CursorUp, category: "Navigation", desc: "Move cursor up", yazi_run: Some("arrow -1"), defaults: &["k", "ArrowUp"], extra: false, extra_keys: &[] },
    ActionDef { id: ActionId::HalfPageUp, category: "Navigation", desc: "Scroll half-page up", yazi_run: Some("arrow -50%"), defaults: &["Ctrl+u", "PageUp"], extra: false, extra_keys: &["PageUp"] },
    ActionDef { id: ActionId::HalfPageDown, category: "Navigation", desc: "Scroll half-page down", yazi_run: Some("arrow 50%"), defaults: &["Ctrl+d", "PageDown"], extra: false, extra_keys: &["PageDown"] },
    ActionDef { id: ActionId::Leave, category: "Navigation", desc: "Go to parent directory", yazi_run: Some("leave"), defaults: &["h", "ArrowLeft"], extra: false, extra_keys: &[] },
    ActionDef { id: ActionId::EnterOrOpen, category: "Navigation", desc: "Enter folder or open file", yazi_run: Some("enter"), defaults: &["l", "ArrowRight", "Enter"], extra: false, extra_keys: &[] },
    ActionDef { id: ActionId::EnterDir, category: "Navigation", desc: "Enter child directory only", yazi_run: Some("enter"), defaults: &[], extra: false, extra_keys: &[] },
    ActionDef { id: ActionId::OpenSelected, category: "Navigation", desc: "Open selected files", yazi_run: Some("open"), defaults: &[], extra: false, extra_keys: &[] },
    ActionDef { id: ActionId::OpenInteractive, category: "Navigation", desc: "Open with… (pick app/opener)", yazi_run: Some("open --interactive"), defaults: &["O"], extra: false, extra_keys: &[] },
    ActionDef { id: ActionId::Top, category: "Navigation", desc: "Jump to first item", yazi_run: Some("arrow top"), defaults: &["g g", "Home"], extra: false, extra_keys: &["Home"] },
    ActionDef { id: ActionId::Bottom, category: "Navigation", desc: "Jump to last item", yazi_run: Some("arrow bot"), defaults: &["G", "End"], extra: false, extra_keys: &["End"] },
    ActionDef { id: ActionId::HistoryBack, category: "Navigation", desc: "History back", yazi_run: Some("back"), defaults: &["H", "Alt+ArrowLeft"], extra: false, extra_keys: &["Alt+ArrowLeft"] },
    ActionDef { id: ActionId::HistoryForward, category: "Navigation", desc: "History forward", yazi_run: Some("forward"), defaults: &["L", "Alt+ArrowRight"], extra: false, extra_keys: &["Alt+ArrowRight"] },
    ActionDef { id: ActionId::GoHome, category: "Navigation", desc: "Jump to Home (~)", yazi_run: Some("cd ~"), defaults: &["~", "g h"], extra: false, extra_keys: &[] },
    ActionDef { id: ActionId::GoConfig, category: "Navigation", desc: "Jump to ~/.config", yazi_run: Some("cd ~/.config"), defaults: &["g c"], extra: false, extra_keys: &[] },
    ActionDef { id: ActionId::GoDownloads, category: "Navigation", desc: "Jump to ~/Downloads", yazi_run: Some("cd ~/Downloads"), defaults: &["g d"], extra: false, extra_keys: &[] },
    ActionDef { id: ActionId::GoRoot, category: "Navigation", desc: "Jump to Root (/)", yazi_run: Some("cd /"), defaults: &["g /"], extra: false, extra_keys: &[] },
    ActionDef { id: ActionId::EditPath, category: "Navigation", desc: "Interactive path input (cd)", yazi_run: Some("cd --interactive"), defaults: &["g Space", "Cmd+l", "Ctrl+l", "g l"], extra: false, extra_keys: &["Cmd+l", "Ctrl+l", "g l"] },

    // Preview
    ActionDef { id: ActionId::QuickLook, category: "Preview", desc: "Quick Look preview", yazi_run: None, defaults: &["Shift+Space"], extra: true, extra_keys: &[] },
    ActionDef { id: ActionId::PreviewDown, category: "Preview", desc: "Scroll preview down", yazi_run: Some("seek 5"), defaults: &["J"], extra: false, extra_keys: &[] },
    ActionDef { id: ActionId::PreviewUp, category: "Preview", desc: "Scroll preview up", yazi_run: Some("seek -5"), defaults: &["K"], extra: false, extra_keys: &[] },
    ActionDef { id: ActionId::TogglePreview, category: "Preview", desc: "Toggle preview pane", yazi_run: None, defaults: &["Cmd+p", "Ctrl+p"], extra: true, extra_keys: &[] },

    // Selection
    ActionDef { id: ActionId::SelectToggle, category: "Selection", desc: "Toggle select & move down", yazi_run: Some("toggle"), defaults: &["Space"], extra: false, extra_keys: &[] },
    ActionDef { id: ActionId::VisualMode, category: "Selection", desc: "Visual selection mode", yazi_run: Some("visual_mode"), defaults: &["v"], extra: false, extra_keys: &[] },
    ActionDef { id: ActionId::DeselectAll, category: "Selection", desc: "Clear all selections", yazi_run: Some("escape --select"), defaults: &["V"], extra: false, extra_keys: &[] },
    ActionDef { id: ActionId::SelectAll, category: "Selection", desc: "Select all files", yazi_run: Some("toggle_all --state=on"), defaults: &["Ctrl+a", "Cmd+a"], extra: false, extra_keys: &["Cmd+a"] },
    ActionDef { id: ActionId::SelectInvert, category: "Selection", desc: "Invert selection", yazi_run: Some("toggle_all"), defaults: &["Ctrl+r"], extra: false, extra_keys: &[] },

    // Files & Clipboard
    ActionDef { id: ActionId::Yank, category: "Files", desc: "Copy (yank) selected", yazi_run: Some("yank"), defaults: &["y"], extra: false, extra_keys: &[] },
    ActionDef { id: ActionId::Cut, category: "Files", desc: "Cut selected", yazi_run: Some("yank --cut"), defaults: &["x"], extra: false, extra_keys: &[] },
    ActionDef { id: ActionId::Unyank, category: "Files", desc: "Clear yank buffer", yazi_run: Some("unyank"), defaults: &["Y", "X"], extra: false, extra_keys: &[] },
    ActionDef { id: ActionId::Paste, category: "Files", desc: "Paste files", yazi_run: Some("paste"), defaults: &["p"], extra: false, extra_keys: &[] },
    ActionDef { id: ActionId::PasteForce, category: "Files", desc: "Paste with overwrite", yazi_run: Some("paste --force"), defaults: &["P"], extra: false, extra_keys: &[] },
    ActionDef { id: ActionId::Create, category: "Files", desc: "Create file or folder (end with /)", yazi_run: Some("create"), defaults: &["a"], extra: false, extra_keys: &[] },
    ActionDef { id: ActionId::Rename, category: "Files", desc: "Rename file (or bulk rename)", yazi_run: Some("rename --cursor=before_ext"), defaults: &["r"], extra: false, extra_keys: &[] },
    ActionDef { id: ActionId::Trash, category: "Files", desc: "Move to Trash (instant)", yazi_run: Some("remove --force"), defaults: &["d", "Delete", "Cmd+Backspace"], extra: false, extra_keys: &["Delete", "Cmd+Backspace"] },
    ActionDef { id: ActionId::DeletePermanent, category: "Files", desc: "Delete permanently", yazi_run: Some("remove --permanently"), defaults: &["D", "Shift+Delete", "Cmd+Shift+Backspace"], extra: false, extra_keys: &["Shift+Delete", "Cmd+Shift+Backspace"] },
    ActionDef { id: ActionId::Undo, category: "Files", desc: "Undo last file operation", yazi_run: None, defaults: &["Cmd+z", "Ctrl+z"], extra: true, extra_keys: &[] },
    ActionDef { id: ActionId::CopyPath, category: "Files", desc: "Copy full path", yazi_run: Some("copy path"), defaults: &["c c"], extra: false, extra_keys: &[] },
    ActionDef { id: ActionId::CopyDir, category: "Files", desc: "Copy parent directory path", yazi_run: Some("copy dirname"), defaults: &["c d"], extra: false, extra_keys: &[] },
    ActionDef { id: ActionId::CopyName, category: "Files", desc: "Copy filename", yazi_run: Some("copy filename"), defaults: &["c f"], extra: false, extra_keys: &[] },
    ActionDef { id: ActionId::CopyNameNoExt, category: "Files", desc: "Copy filename without ext", yazi_run: Some("copy name_without_ext"), defaults: &["c n"], extra: false, extra_keys: &[] },

    // Search, Filter & Sort
    ActionDef { id: ActionId::ToggleHidden, category: "Search & Sort", desc: "Toggle hidden files", yazi_run: Some("hidden toggle"), defaults: &["."], extra: false, extra_keys: &[] },
    ActionDef { id: ActionId::FindNext, category: "Search & Sort", desc: "Find by name forward", yazi_run: Some("find --smart"), defaults: &["/"], extra: false, extra_keys: &[] },
    ActionDef { id: ActionId::FindPrev, category: "Search & Sort", desc: "Find by name backward", yazi_run: Some("find --previous --smart"), defaults: &["?"], extra: false, extra_keys: &[] },
    ActionDef { id: ActionId::FindNextMatch, category: "Search & Sort", desc: "Next find match", yazi_run: Some("find_arrow"), defaults: &["n"], extra: false, extra_keys: &[] },
    ActionDef { id: ActionId::FindPrevMatch, category: "Search & Sort", desc: "Previous find match", yazi_run: Some("find_arrow --previous"), defaults: &["N"], extra: false, extra_keys: &[] },
    ActionDef { id: ActionId::Filter, category: "Search & Sort", desc: "Live filter directory", yazi_run: Some("filter --smart"), defaults: &["f"], extra: false, extra_keys: &[] },
    ActionDef { id: ActionId::Search, category: "Search & Sort", desc: "Search filenames (fd)", yazi_run: Some("search --via=fd"), defaults: &["s", "Cmd+f", "Ctrl+f"], extra: false, extra_keys: &["Cmd+f", "Ctrl+f"] },
    ActionDef { id: ActionId::SearchContent, category: "Search & Sort", desc: "Search contents (ripgrep)", yazi_run: Some("search --via=rg"), defaults: &["S", "Cmd+Shift+f", "Ctrl+Shift+f"], extra: false, extra_keys: &["Cmd+Shift+f", "Ctrl+Shift+f"] },
    ActionDef { id: ActionId::Zoxide, category: "Search & Sort", desc: "Jump via zoxide", yazi_run: Some("plugin zoxide"), defaults: &["z"], extra: false, extra_keys: &[] },
    ActionDef { id: ActionId::Fzf, category: "Search & Sort", desc: "Fuzzy find files (fzf)", yazi_run: Some("plugin fzf"), defaults: &["Z"], extra: false, extra_keys: &[] },
    ActionDef { id: ActionId::SortMtime, category: "Search & Sort", desc: "Sort by modified time", yazi_run: Some("sort mtime --reverse=no"), defaults: &[", m"], extra: false, extra_keys: &[] },
    ActionDef { id: ActionId::SortMtimeRev, category: "Search & Sort", desc: "Sort by modified (reverse)", yazi_run: Some("sort mtime --reverse"), defaults: &[", M"], extra: false, extra_keys: &[] },
    ActionDef { id: ActionId::SortBtime, category: "Search & Sort", desc: "Sort by created time", yazi_run: Some("sort btime --reverse=no"), defaults: &[", b"], extra: false, extra_keys: &[] },
    ActionDef { id: ActionId::SortBtimeRev, category: "Search & Sort", desc: "Sort by created (reverse)", yazi_run: Some("sort btime --reverse"), defaults: &[", B"], extra: false, extra_keys: &[] },
    ActionDef { id: ActionId::SortExt, category: "Search & Sort", desc: "Sort by extension", yazi_run: Some("sort extension --reverse=no"), defaults: &[", e"], extra: false, extra_keys: &[] },
    ActionDef { id: ActionId::SortExtRev, category: "Search & Sort", desc: "Sort by extension (reverse)", yazi_run: Some("sort extension --reverse"), defaults: &[", E"], extra: false, extra_keys: &[] },
    ActionDef { id: ActionId::SortAlpha, category: "Search & Sort", desc: "Sort alphabetically", yazi_run: Some("sort alphabetical --reverse=no"), defaults: &[", a"], extra: false, extra_keys: &[] },
    ActionDef { id: ActionId::SortAlphaRev, category: "Search & Sort", desc: "Sort alphabetically (reverse)", yazi_run: Some("sort alphabetical --reverse"), defaults: &[", A"], extra: false, extra_keys: &[] },
    ActionDef { id: ActionId::SortNatural, category: "Search & Sort", desc: "Sort naturally", yazi_run: Some("sort natural --reverse=no"), defaults: &[", n"], extra: false, extra_keys: &[] },
    ActionDef { id: ActionId::SortNaturalRev, category: "Search & Sort", desc: "Sort naturally (reverse)", yazi_run: Some("sort natural --reverse"), defaults: &[", N"], extra: false, extra_keys: &[] },
    ActionDef { id: ActionId::SortSize, category: "Search & Sort", desc: "Sort by size", yazi_run: Some("sort size --reverse=no"), defaults: &[", s"], extra: false, extra_keys: &[] },
    ActionDef { id: ActionId::SortSizeRev, category: "Search & Sort", desc: "Sort by size (reverse)", yazi_run: Some("sort size --reverse"), defaults: &[", S"], extra: false, extra_keys: &[] },
    ActionDef { id: ActionId::LinemodeSize, category: "Search & Sort", desc: "Linemode: size", yazi_run: Some("linemode size"), defaults: &["m s"], extra: false, extra_keys: &[] },
    ActionDef { id: ActionId::LinemodePerms, category: "Search & Sort", desc: "Linemode: permissions", yazi_run: Some("linemode permissions"), defaults: &["m p"], extra: false, extra_keys: &[] },
    ActionDef { id: ActionId::LinemodeBtime, category: "Search & Sort", desc: "Linemode: btime (created)", yazi_run: Some("linemode btime"), defaults: &["m b"], extra: false, extra_keys: &[] },
    ActionDef { id: ActionId::LinemodeMtime, category: "Search & Sort", desc: "Linemode: mtime (modified)", yazi_run: Some("linemode mtime"), defaults: &["m m"], extra: false, extra_keys: &[] },
    ActionDef { id: ActionId::LinemodeOwner, category: "Search & Sort", desc: "Linemode: owner", yazi_run: Some("linemode owner"), defaults: &["m o"], extra: false, extra_keys: &[] },
    ActionDef { id: ActionId::LinemodeNone, category: "Search & Sort", desc: "Linemode: none", yazi_run: Some("linemode none"), defaults: &["m n"], extra: false, extra_keys: &[] },
    ActionDef { id: ActionId::Refresh, category: "Search & Sort", desc: "Refresh directory", yazi_run: Some("refresh"), defaults: &["R", "F5"], extra: false, extra_keys: &["F5"] },

    // Shell
    ActionDef { id: ActionId::ShellBg, category: "Shell", desc: "Run shell command (background)", yazi_run: Some("shell --interactive"), defaults: &[";"], extra: false, extra_keys: &[] },
    ActionDef { id: ActionId::ShellInteractive, category: "Shell", desc: "Run shell command (blocking)", yazi_run: Some("shell --block --interactive"), defaults: &[":"], extra: false, extra_keys: &[] },

    // Tabs & Panes
    ActionDef { id: ActionId::TabNew, category: "Tabs & Panes", desc: "New tab", yazi_run: Some("tab_create --current"), defaults: &["t", "Cmd+t", "Ctrl+t"], extra: false, extra_keys: &["Cmd+t", "Ctrl+t"] },
    ActionDef { id: ActionId::TabClose, category: "Tabs & Panes", desc: "Close active tab", yazi_run: Some("close"), defaults: &["Ctrl+c", "Cmd+w", "Ctrl+w"], extra: false, extra_keys: &["Cmd+w", "Ctrl+w"] },
    ActionDef { id: ActionId::TabPrev, category: "Tabs & Panes", desc: "Previous tab", yazi_run: Some("tab_switch -1 --relative"), defaults: &["["], extra: false, extra_keys: &[] },
    ActionDef { id: ActionId::TabNext, category: "Tabs & Panes", desc: "Next tab", yazi_run: Some("tab_switch 1 --relative"), defaults: &["]"], extra: false, extra_keys: &[] },
    ActionDef { id: ActionId::SplitToggle, category: "Tabs & Panes", desc: "Toggle split pane", yazi_run: None, defaults: &["Cmd+\\", "Ctrl+\\"], extra: true, extra_keys: &[] },
    ActionDef { id: ActionId::SplitOrientation, category: "Tabs & Panes", desc: "Toggle horizontal/vertical split", yazi_run: None, defaults: &["Cmd+Shift+\\", "Ctrl+Shift+\\"], extra: true, extra_keys: &[] },
    ActionDef { id: ActionId::SplitFocus, category: "Tabs & Panes", desc: "Switch active split pane", yazi_run: None, defaults: &["Ctrl+Tab", "Shift+Tab"], extra: true, extra_keys: &[] },
    ActionDef { id: ActionId::CopyToOtherPane, category: "Tabs & Panes", desc: "Copy selected to other pane", yazi_run: None, defaults: &["F6"], extra: true, extra_keys: &[] },

    // System & Info
    ActionDef { id: ActionId::Spot, category: "System", desc: "File details & permissions (spot)", yazi_run: Some("spot"), defaults: &["Tab"], extra: false, extra_keys: &[] },
    ActionDef { id: ActionId::TasksShow, category: "System", desc: "Show background tasks", yazi_run: Some("tasks:show"), defaults: &["w"], extra: false, extra_keys: &[] },
    ActionDef { id: ActionId::Escape, category: "System", desc: "Clear filter / selection / yank", yazi_run: Some("escape"), defaults: &["Escape"], extra: false, extra_keys: &[] },
    ActionDef { id: ActionId::Help, category: "System", desc: "Settings & Keybindings", yazi_run: Some("help"), defaults: &["F1", "Cmd+,", "Ctrl+,"], extra: false, extra_keys: &["Cmd+,", "Ctrl+,"] },
    ActionDef { id: ActionId::Quit, category: "System", desc: "Quit (save cwd if requested)", yazi_run: Some("quit"), defaults: &["q", "Cmd+q"], extra: false, extra_keys: &["Cmd+q"] },
    ActionDef { id: ActionId::QuitNoCwd, category: "System", desc: "Quit without saving cwd", yazi_run: Some("quit --no-cwd-file"), defaults: &["Q"], extra: false, extra_keys: &[] },
];

/// Looks up the static [`ActionDef`] metadata for `id`.
pub fn action_def(id: ActionId) -> Option<&'static ActionDef> {
    ACTION_DEFS.iter().find(|def| def.id == id)
}

/// Returns the canonical `run` string used when serializing `id` into `keymap.toml`.
pub fn canonical_run_for_action(id: ActionId) -> &'static str {
    if let Some(run) = action_def(id).and_then(|d| d.yazi_run) {
        return run;
    }
    match id {
        ActionId::QuickLook => "maozi:quick_look",
        ActionId::TogglePreview => "maozi:toggle_preview",
        ActionId::Undo => "maozi:undo",
        ActionId::SplitToggle => "maozi:split_toggle",
        ActionId::SplitOrientation => "maozi:split_orientation",
        ActionId::SplitFocus => "maozi:split_focus",
        ActionId::CopyToOtherPane => "maozi:copy_to_other_pane",
        _ => "noop",
    }
}
