//! Configuration types representing parsed `yazi.toml`, `keymap.toml`, and Glaza TOML overlays.

use crate::plugins::{
    GlazaPluginsConfig, InstalledPlugin, PluginConfig, YaziPackageDep,
};
use crate::toolbar::ToolbarConfig;
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, HashMap},
    path::PathBuf,
};

/// Supported `mgr.sort_by` keys accepted by Yazi and glaza.
pub const SUPPORTED_SORT_KEYS: &[&str] = &[
    "none",
    "mtime",
    "btime",
    "extension",
    "alphabetical",
    "natural",
    "size",
    "random",
];

/// `[mgr]` configuration section.
#[derive(Debug, Clone)]
pub struct MgrConfig {
    pub ratio: [u16; 3],
    pub sort_by: String,
    pub sort_sensitive: bool,
    pub sort_reverse: bool,
    pub sort_dir_first: bool,
    pub sort_translit: bool,
    pub linemode: String,
    pub show_hidden: bool,
    pub show_symlink: bool,
    pub scrolloff: usize,
}

impl Default for MgrConfig {
    fn default() -> Self {
        Self {
            ratio: [1, 3, 4],
            sort_by: "natural".to_owned(),
            sort_sensitive: false,
            sort_reverse: false,
            sort_dir_first: true,
            sort_translit: false,
            linemode: "size".to_owned(),
            show_hidden: false,
            show_symlink: true,
            scrolloff: 5,
        }
    }
}

/// `[preview]` configuration section.
#[derive(Debug, Clone)]
pub struct PreviewConfig {
    pub max_width: u32,
    pub max_height: u32,
    pub tab_size: usize,
}

impl Default for PreviewConfig {
    fn default() -> Self {
        Self {
            max_width: 1280,
            max_height: 1280,
            tab_size: 2,
        }
    }
}

/// Single command entry under `[opener.<group>]`.
#[derive(Debug, Clone, Deserialize)]
pub struct OpenerRule {
    pub run: String,
    #[serde(default)]
    pub desc: Option<String>,
    #[serde(rename = "for", default)]
    pub for_os: Option<String>,
    #[serde(default)]
    pub block: bool,
}

impl OpenerRule {
    /// Returns `true` if this opener applies to the current compilation target OS.
    pub fn matches_current_os(&self) -> bool {
        match self.for_os.as_deref() {
            None | Some("") | Some("all") => true,
            Some("unix") => cfg!(unix),
            Some("macos") => cfg!(target_os = "macos"),
            Some("linux") => cfg!(target_os = "linux"),
            Some("windows") => cfg!(windows),
            Some(_) => false,
        }
    }

    /// Returns the human-readable description if non-empty, otherwise the `run` command.
    pub fn label(&self) -> &str {
        self.desc
            .as_deref()
            .filter(|s| !s.is_empty())
            .unwrap_or(&self.run)
    }
}

/// Rule under `[open]` mapping path/MIME patterns to opener group names.
#[derive(Debug, Clone, Deserialize)]
pub struct OpenRule {
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub url: Option<String>,
    #[serde(default)]
    pub mime: Option<String>,
    #[serde(
        rename = "use",
        default,
        deserialize_with = "crate::loader::deserialize_string_or_vec"
    )]
    pub use_openers: Vec<String>,
}

/// Single keybinding rule in `keymap.toml`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct YaziKeyRule {
    #[serde(deserialize_with = "crate::loader::deserialize_string_or_vec")]
    pub on: Vec<String>,
    #[serde(
        alias = "exec",
        deserialize_with = "crate::loader::deserialize_string_or_vec"
    )]
    pub run: Vec<String>,
    #[serde(default)]
    pub desc: Option<String>,
    #[serde(rename = "for", default)]
    pub for_os: Option<String>,
}

impl YaziKeyRule {
    /// Returns `true` if this keybinding applies to the current compilation target OS.
    pub fn matches_current_os(&self) -> bool {
        match self.for_os.as_deref() {
            None | Some("") | Some("all") => true,
            Some("unix") => cfg!(unix),
            Some("macos") => cfg!(target_os = "macos"),
            Some("linux") => cfg!(target_os = "linux"),
            Some("windows") => cfg!(windows),
            Some(_) => false,
        }
    }
}

/// `[mgr]` section of `keymap.toml`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
pub struct KeymapMgrSection {
    #[serde(default)]
    pub keymap: Option<Vec<YaziKeyRule>>,
    #[serde(default)]
    pub prepend_keymap: Vec<YaziKeyRule>,
    #[serde(default)]
    pub append_keymap: Vec<YaziKeyRule>,
}

impl KeymapMgrSection {
    /// Returns `true` when no keymap rules or overrides are configured.
    pub fn is_empty(&self) -> bool {
        self.keymap.is_none() && self.prepend_keymap.is_empty() && self.append_keymap.is_empty()
    }
}

/// Aggregated Yazi configuration loaded from `yazi.toml`, `keymap.toml`, `package.toml`, and `plugins/`.
#[derive(Debug, Clone)]
pub struct YaziConfig {
    pub config_dir: Option<PathBuf>,
    pub mgr: MgrConfig,
    pub preview: PreviewConfig,
    pub openers: HashMap<String, Vec<OpenerRule>>,
    pub open_rules: Vec<OpenRule>,
    pub keymap_mgr: KeymapMgrSection,
    pub plugin: PluginConfig,
    pub has_init_lua: bool,
    pub plugin_deps: Vec<YaziPackageDep>,
    pub flavor_deps: Vec<YaziPackageDep>,
    pub installed_plugins: Vec<InstalledPlugin>,
    pub plugins_enabled: bool,
    pub run_plugin_previewers: bool,
    pub run_plugin_spotters: bool,
    pub disabled_plugins: Vec<String>,
}

impl Default for YaziConfig {
    fn default() -> Self {
        Self {
            config_dir: None,
            mgr: MgrConfig::default(),
            preview: PreviewConfig::default(),
            openers: HashMap::new(),
            open_rules: Vec::new(),
            keymap_mgr: KeymapMgrSection::default(),
            plugin: PluginConfig::default(),
            has_init_lua: false,
            plugin_deps: Vec::new(),
            flavor_deps: Vec::new(),
            installed_plugins: Vec::new(),
            plugins_enabled: true,
            run_plugin_previewers: true,
            run_plugin_spotters: true,
            disabled_plugins: Vec::new(),
        }
    }
}

/// Active keymap preset mode.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum KeymapMode {
    #[default]
    YaziPlus,
    StrictYazi,
}

/// Default Quick Look file size ceiling in MiB.
pub const DEFAULT_QUICKLOOK_MAX_MB: u64 = 64;

/// `[ui]` section of `~/.config/glaza/config.toml`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct GlazaUiConfig {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub theme: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub font_family: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mono_size: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub body_size: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub row_height: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub show_preview: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub show_metadata: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quicklook_max_mb: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub terminal_app: Option<String>,
}

impl GlazaUiConfig {
    /// Returns `true` when all UI overlay fields are unset.
    pub fn is_empty(&self) -> bool {
        self.theme.is_none()
            && self.font_family.is_none()
            && self.mono_size.is_none()
            && self.body_size.is_none()
            && self.row_height.is_none()
            && self.show_preview.is_none()
            && self.show_metadata.is_none()
            && self.quicklook_max_mb.is_none()
            && self.terminal_app.is_none()
    }

    /// Returns the configured Quick Look size limit in MiB (`1..=1024`, default 64 MiB).
    pub fn effective_quicklook_max_mb(&self) -> u64 {
        self.quicklook_max_mb
            .unwrap_or(DEFAULT_QUICKLOOK_MAX_MB)
            .clamp(1, 1024)
    }

    /// Returns the external terminal app/executable configured for opening shells (defaults to the OS default).
    pub fn effective_terminal_app(&self) -> &str {
        self.terminal_app
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| glaza_platform::default_terminal_app())
    }
}

/// `[keymap]` section of `~/.config/glaza/config.toml`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct GlazaKeymapConfig {
    #[serde(default)]
    pub mode: KeymapMode,
}

/// Optional `[mgr]` overrides in `~/.config/glaza/config.toml` layered over `yazi.toml`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct MgrOverlayConfig {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ratio: Option<[u16; 3]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sort_by: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sort_sensitive: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sort_reverse: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sort_dir_first: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sort_translit: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub linemode: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub show_hidden: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub show_symlink: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scrolloff: Option<usize>,
}

impl MgrOverlayConfig {
    /// Returns `true` when no `[mgr]` fields are overridden.
    pub fn is_empty(&self) -> bool {
        self.ratio.is_none()
            && self.sort_by.is_none()
            && self.sort_sensitive.is_none()
            && self.sort_reverse.is_none()
            && self.sort_dir_first.is_none()
            && self.sort_translit.is_none()
            && self.linemode.is_none()
            && self.show_hidden.is_none()
            && self.show_symlink.is_none()
            && self.scrolloff.is_none()
    }
}

/// Optional `[preview]` overrides in `~/.config/glaza/config.toml` layered over `yazi.toml`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PreviewOverlayConfig {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_width: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_height: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tab_size: Option<usize>,
}

impl PreviewOverlayConfig {
    /// Returns `true` when no `[preview]` fields are overridden.
    pub fn is_empty(&self) -> bool {
        self.max_width.is_none() && self.max_height.is_none() && self.tab_size.is_none()
    }
}

/// Glaza's own TOML configuration layered on top of the user's Yazi config.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct GlazaConfig {
    #[serde(skip)]
    pub config_dir: Option<PathBuf>,
    #[serde(default, skip_serializing_if = "GlazaUiConfig::is_empty")]
    pub ui: GlazaUiConfig,
    #[serde(default)]
    pub keymap: GlazaKeymapConfig,
    #[serde(default, skip_serializing_if = "MgrOverlayConfig::is_empty")]
    pub mgr: MgrOverlayConfig,
    #[serde(default, skip_serializing_if = "PreviewOverlayConfig::is_empty")]
    pub preview: PreviewOverlayConfig,
    #[serde(default, skip_serializing_if = "GlazaPluginsConfig::is_default")]
    pub plugins: GlazaPluginsConfig,
    #[serde(default, skip_serializing_if = "ToolbarConfig::is_default")]
    pub toolbar: ToolbarConfig,
    /// Optional `[tools]` path overrides (`ffmpeg`, `ffprobe`, `yazi`, `ya`, `pdftoppm`, `fd`, `rg`, etc.).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub tools: BTreeMap<String, String>,
    #[serde(skip)]
    pub keymap_mgr: KeymapMgrSection,
}
