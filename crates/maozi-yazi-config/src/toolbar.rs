//! Configurable toolbar layout, item catalog, and icon/text display style.

use serde::{Deserialize, Serialize};

/// Visual density mode for toolbar action buttons.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ToolbarStyle {
    IconsOnly,
    #[default]
    IconAndText,
    TextOnly,
}

impl ToolbarStyle {
    /// Human-readable label shown in Settings.
    pub fn label(self) -> &'static str {
        match self {
            Self::IconsOnly => "Icons Only",
            Self::IconAndText => "Icon + Text",
            Self::TextOnly => "Text Only",
        }
    }
}

/// Ordered toolbar item identifier persisted under `[toolbar].items` in `config.toml`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ToolbarItemId {
    Back,
    Forward,
    Up,
    Path,
    Spacer,
    Separator,
    Filter,
    Search,
    Hidden,
    Sort,
    SortReverse,
    Linemode,
    Split,
    Preview,
    Create,
    Rename,
    Copy,
    Cut,
    Paste,
    Trash,
    Undo,
    QuickLook,
    Spot,
    SelectAll,
    CopyPath,
    OpenWith,
    Shell,
    Tasks,
    Refresh,
    Settings,
}

/// Static catalog metadata for a [`ToolbarItemId`].
#[derive(Debug, Clone, Copy)]
pub struct ToolbarItemDef {
    pub id: ToolbarItemId,
    pub key: &'static str,
    pub label: &'static str,
    pub category: &'static str,
    pub repeatable: bool,
}

/// Complete catalog of configurable toolbar items exposed in Settings and `config.toml`.
pub const TOOLBAR_ITEM_CATALOG: &[ToolbarItemDef] = &[
    ToolbarItemDef { id: ToolbarItemId::Back, key: "back", label: "Back", category: "Navigation", repeatable: false },
    ToolbarItemDef { id: ToolbarItemId::Forward, key: "forward", label: "Forward", category: "Navigation", repeatable: false },
    ToolbarItemDef { id: ToolbarItemId::Up, key: "up", label: "Parent", category: "Navigation", repeatable: false },
    ToolbarItemDef { id: ToolbarItemId::Path, key: "path", label: "Path Bar", category: "Layout", repeatable: false },
    ToolbarItemDef { id: ToolbarItemId::Spacer, key: "spacer", label: "Spacer", category: "Layout", repeatable: true },
    ToolbarItemDef { id: ToolbarItemId::Separator, key: "separator", label: "Divider |", category: "Layout", repeatable: true },
    ToolbarItemDef { id: ToolbarItemId::Filter, key: "filter", label: "Filter", category: "Search & View", repeatable: false },
    ToolbarItemDef { id: ToolbarItemId::Search, key: "search", label: "Search", category: "Search & View", repeatable: false },
    ToolbarItemDef { id: ToolbarItemId::Hidden, key: "hidden", label: "Hidden", category: "Search & View", repeatable: false },
    ToolbarItemDef { id: ToolbarItemId::Sort, key: "sort", label: "Sort", category: "Search & View", repeatable: false },
    ToolbarItemDef { id: ToolbarItemId::SortReverse, key: "sort_reverse", label: "Reverse", category: "Search & View", repeatable: false },
    ToolbarItemDef { id: ToolbarItemId::Linemode, key: "linemode", label: "Column", category: "Search & View", repeatable: false },
    ToolbarItemDef { id: ToolbarItemId::Split, key: "split", label: "Split", category: "Search & View", repeatable: false },
    ToolbarItemDef { id: ToolbarItemId::Preview, key: "preview", label: "Preview", category: "Search & View", repeatable: false },
    ToolbarItemDef { id: ToolbarItemId::Create, key: "create", label: "New", category: "File Ops", repeatable: false },
    ToolbarItemDef { id: ToolbarItemId::Rename, key: "rename", label: "Rename", category: "File Ops", repeatable: false },
    ToolbarItemDef { id: ToolbarItemId::Copy, key: "copy", label: "Copy", category: "File Ops", repeatable: false },
    ToolbarItemDef { id: ToolbarItemId::Cut, key: "cut", label: "Cut", category: "File Ops", repeatable: false },
    ToolbarItemDef { id: ToolbarItemId::Paste, key: "paste", label: "Paste", category: "File Ops", repeatable: false },
    ToolbarItemDef { id: ToolbarItemId::Trash, key: "trash", label: "Trash", category: "File Ops", repeatable: false },
    ToolbarItemDef { id: ToolbarItemId::Undo, key: "undo", label: "Undo", category: "File Ops", repeatable: false },
    ToolbarItemDef { id: ToolbarItemId::SelectAll, key: "select_all", label: "Select All", category: "File Ops", repeatable: false },
    ToolbarItemDef { id: ToolbarItemId::CopyPath, key: "copy_path", label: "Copy Path", category: "File Ops", repeatable: false },
    ToolbarItemDef { id: ToolbarItemId::QuickLook, key: "quick_look", label: "Quick Look", category: "Inspect & Tools", repeatable: false },
    ToolbarItemDef { id: ToolbarItemId::Spot, key: "spot", label: "Info", category: "Inspect & Tools", repeatable: false },
    ToolbarItemDef { id: ToolbarItemId::OpenWith, key: "open_with", label: "Open With", category: "Inspect & Tools", repeatable: false },
    ToolbarItemDef { id: ToolbarItemId::Shell, key: "shell", label: "Shell", category: "Inspect & Tools", repeatable: false },
    ToolbarItemDef { id: ToolbarItemId::Tasks, key: "tasks", label: "Tasks", category: "Inspect & Tools", repeatable: false },
    ToolbarItemDef { id: ToolbarItemId::Refresh, key: "refresh", label: "Refresh", category: "System", repeatable: false },
    ToolbarItemDef { id: ToolbarItemId::Settings, key: "settings", label: "Settings", category: "System", repeatable: false },
];

impl ToolbarItemId {
    /// Looks up static catalog metadata for `self`.
    pub fn def(self) -> &'static ToolbarItemDef {
        TOOLBAR_ITEM_CATALOG
            .iter()
            .find(|d| d.id == self)
            .expect("all ToolbarItemId variants exist in TOOLBAR_ITEM_CATALOG")
    }

    /// Returns `true` when `self` expands horizontally to fill remaining bar space.
    pub fn is_flexible(self) -> bool {
        matches!(self, Self::Path | Self::Spacer)
    }
}

/// Returns Maozi's default ordered toolbar layout.
pub fn default_toolbar_items() -> Vec<ToolbarItemId> {
    vec![
        ToolbarItemId::Back,
        ToolbarItemId::Forward,
        ToolbarItemId::Up,
        ToolbarItemId::Path,
        ToolbarItemId::Filter,
        ToolbarItemId::Search,
        ToolbarItemId::Hidden,
        ToolbarItemId::Sort,
        ToolbarItemId::SortReverse,
        ToolbarItemId::Linemode,
        ToolbarItemId::Separator,
        ToolbarItemId::Create,
        ToolbarItemId::Undo,
        ToolbarItemId::Refresh,
        ToolbarItemId::Settings,
    ]
}

/// Minimalist icon-first preset modeled after compact desktop file-manager toolbars.
pub fn compact_icon_preset() -> ToolbarConfig {
    ToolbarConfig {
        style: ToolbarStyle::IconsOnly,
        items: vec![
            ToolbarItemId::Back,
            ToolbarItemId::Forward,
            ToolbarItemId::Up,
            ToolbarItemId::Path,
            ToolbarItemId::Create,
            ToolbarItemId::Rename,
            ToolbarItemId::Copy,
            ToolbarItemId::Cut,
            ToolbarItemId::Paste,
            ToolbarItemId::Trash,
            ToolbarItemId::Separator,
            ToolbarItemId::QuickLook,
            ToolbarItemId::Spot,
            ToolbarItemId::Hidden,
            ToolbarItemId::Sort,
            ToolbarItemId::SortReverse,
            ToolbarItemId::Linemode,
            ToolbarItemId::Separator,
            ToolbarItemId::CopyPath,
            ToolbarItemId::Split,
            ToolbarItemId::Preview,
            ToolbarItemId::Separator,
            ToolbarItemId::Search,
            ToolbarItemId::Refresh,
            ToolbarItemId::Settings,
        ],
    }
}

/// `[toolbar]` section of `~/.config/maozi/config.toml`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ToolbarConfig {
    #[serde(default)]
    pub style: ToolbarStyle,
    #[serde(default = "default_toolbar_items")]
    pub items: Vec<ToolbarItemId>,
}

impl Default for ToolbarConfig {
    fn default() -> Self {
        Self {
            style: ToolbarStyle::default(),
            items: default_toolbar_items(),
        }
    }
}

impl ToolbarConfig {
    /// Returns `true` when style and ordered items match defaults cleanly.
    pub fn is_default(&self) -> bool {
        self.style == ToolbarStyle::default() && self.items == default_toolbar_items()
    }
}
