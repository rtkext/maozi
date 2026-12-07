//! Yazi plugin discovery, `[plugin]` pipeline parsing, `package.toml` inspection, and argument splitting.

use crate::loader::{escape_toml_str, glob_match};
use serde::{Deserialize, Serialize};
use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
};

/// Single rule inside `[plugin]` (`fetchers`, `preloaders`, `previewers`, `spotters`) in `yazi.toml`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct PluginRule {
    #[serde(default)]
    pub id: Option<String>,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub url: Option<String>,
    #[serde(default)]
    pub mime: Option<String>,
    pub run: String,
    #[serde(default)]
    pub prio: Option<String>,
    #[serde(rename = "for", default)]
    pub for_os: Option<String>,
}

impl PluginRule {
    /// Returns `true` if this rule applies to the current compilation target OS.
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

    /// Returns the base plugin name from `run` (e.g. `"piper -- bat"` -> `"piper"`).
    pub fn plugin_name(&self) -> &str {
        self.run
            .split_whitespace()
            .next()
            .unwrap_or("")
            .trim()
    }

    /// Returns CLI-style arguments passed to the plugin in `run` (tokens after the plugin name and optional `--`).
    pub fn plugin_args(&self) -> Vec<String> {
        let mut parts = split_command_args(&self.run);
        if parts.is_empty() {
            return Vec::new();
        }
        parts.remove(0);
        if parts.first().is_some_and(|s| s == "--") {
            parts.remove(0);
        }
        parts
    }

    /// Returns `true` if `path`/`is_dir`/`mime` matches this rule's `url`/`name`/`mime` predicates.
    pub fn matches_entry(&self, path: &Path, is_dir: bool, mime: Option<&str>) -> bool {
        if !self.matches_current_os() {
            return false;
        }
        let file_name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
        let path_str = path.to_string_lossy();
        let url_pat = self.url.as_deref().or(self.name.as_deref());

        if let Some(pat) = url_pat {
            let matched_url = if let Some(stripped) = pat.strip_suffix('/') {
                is_dir && (glob_match(stripped, file_name) || glob_match(pat, &path_str))
            } else if pat.contains('/') {
                glob_match(pat, &path_str)
            } else {
                glob_match(pat, file_name) || glob_match(pat, &path_str)
            };
            if !matched_url {
                return false;
            }
        }

        if let Some(mime_pat) = self.mime.as_deref() {
            if mime_pat == "*" || mime_pat == "*/*" {
                return true;
            }
            if is_dir && mime_pat == "inode/directory" {
                return true;
            }
            let Some(actual_mime) = mime else {
                return false;
            };
            if !glob_match(mime_pat, actual_mime) {
                return false;
            }
        }

        url_pat.is_some() || self.mime.is_some()
    }

    /// Formats this rule as a TOML inline table for runtime `yazi.toml` generation.
    pub fn to_inline_toml(&self) -> String {
        let mut fields = Vec::new();
        if let Some(id) = &self.id {
            fields.push(format!("id = \"{}\"", escape_toml_str(id)));
        }
        if let Some(url) = &self.url {
            fields.push(format!("url = \"{}\"", escape_toml_str(url)));
        } else if let Some(name) = &self.name {
            fields.push(format!("name = \"{}\"", escape_toml_str(name)));
        }
        if let Some(mime) = &self.mime {
            fields.push(format!("mime = \"{}\"", escape_toml_str(mime)));
        }
        fields.push(format!("run = \"{}\"", escape_toml_str(&self.run)));
        if let Some(prio) = &self.prio {
            fields.push(format!("prio = \"{}\"", escape_toml_str(prio)));
        }
        if let Some(for_os) = &self.for_os {
            fields.push(format!("for = \"{}\"", escape_toml_str(for_os)));
        }
        format!("{{ {} }}", fields.join(", "))
    }
}

/// Raw `[plugin]` section deserialized from `yazi.toml`.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct RawPluginToml {
    pub fetchers: Option<Vec<PluginRule>>,
    #[serde(default)]
    pub prepend_fetchers: Vec<PluginRule>,
    #[serde(default)]
    pub append_fetchers: Vec<PluginRule>,
    pub preloaders: Option<Vec<PluginRule>>,
    #[serde(default)]
    pub prepend_preloaders: Vec<PluginRule>,
    #[serde(default)]
    pub append_preloaders: Vec<PluginRule>,
    pub previewers: Option<Vec<PluginRule>>,
    #[serde(default)]
    pub prepend_previewers: Vec<PluginRule>,
    #[serde(default)]
    pub append_previewers: Vec<PluginRule>,
    pub spotters: Option<Vec<PluginRule>>,
    #[serde(default)]
    pub prepend_spotters: Vec<PluginRule>,
    #[serde(default)]
    pub append_spotters: Vec<PluginRule>,
}

/// Resolved `[plugin]` pipeline configuration from `yazi.toml`.
#[derive(Debug, Clone, Default)]
pub struct PluginConfig {
    pub raw_fetchers: Option<Vec<PluginRule>>,
    pub prepend_fetchers: Vec<PluginRule>,
    pub append_fetchers: Vec<PluginRule>,
    pub fetchers: Vec<PluginRule>,
    pub preloaders: Vec<PluginRule>,
    pub previewers: Vec<PluginRule>,
    pub spotters: Vec<PluginRule>,
}

impl PluginConfig {
    /// Builds resolved pipeline lists from raw `yazi.toml` `[plugin]` tables.
    pub fn from_raw(raw: RawPluginToml) -> Self {
        let fetchers = merge_pipeline(
            raw.prepend_fetchers.clone(),
            raw.fetchers.clone(),
            raw.append_fetchers.clone(),
        );
        let preloaders = merge_pipeline(raw.prepend_preloaders, raw.preloaders, raw.append_preloaders);
        let previewers = merge_pipeline(raw.prepend_previewers, raw.previewers, raw.append_previewers);
        let spotters = merge_pipeline(raw.prepend_spotters, raw.spotters, raw.append_spotters);
        Self {
            raw_fetchers: raw.fetchers,
            prepend_fetchers: raw.prepend_fetchers,
            append_fetchers: raw.append_fetchers,
            fetchers,
            preloaders,
            previewers,
            spotters,
        }
    }
}

fn merge_pipeline(
    mut prepend: Vec<PluginRule>,
    base: Option<Vec<PluginRule>>,
    append: Vec<PluginRule>,
) -> Vec<PluginRule> {
    if let Some(b) = base {
        prepend.extend(b);
    }
    prepend.extend(append);
    prepend
}

/// Package dependency entry from `~/.config/yazi/package.toml`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct YaziPackageDep {
    #[serde(rename = "use")]
    pub use_repo: String,
    #[serde(default)]
    pub rev: Option<String>,
    #[serde(default)]
    pub hash: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
struct RawPackageToml {
    #[serde(default)]
    plugin: RawPackageSection,
    #[serde(default)]
    flavor: RawPackageSection,
}

#[derive(Debug, Default, Deserialize)]
struct RawPackageSection {
    #[serde(default)]
    deps: Vec<YaziPackageDep>,
}

/// Metadata for an installed `<name>.yazi` plugin directory under `~/.config/yazi/plugins/`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstalledPlugin {
    pub name: String,
    pub path: PathBuf,
    pub package_use: Option<String>,
    pub has_main_lua: bool,
    pub has_entry: bool,
    pub has_peek: bool,
    pub has_spot: bool,
    pub has_fetch: bool,
    pub has_preload: bool,
    pub has_setup: bool,
    pub summary: Option<String>,
}

impl InstalledPlugin {
    /// Returns a compact list of Yazi plugin API capabilities detected in `main.lua`.
    pub fn capabilities(&self) -> Vec<&'static str> {
        let mut caps = Vec::new();
        if self.has_entry {
            caps.push("entry");
        }
        if self.has_fetch {
            caps.push("fetch");
        }
        if self.has_peek {
            caps.push("peek");
        }
        if self.has_spot {
            caps.push("spot");
        }
        if self.has_preload {
            caps.push("preload");
        }
        if self.has_setup {
            caps.push("setup");
        }
        caps
    }
}

/// Native OS Trash backend when delegating Trash operations to `native-trash.yazi`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NativeTrashBackend {
    /// Disabled: use Yazi's built-in `remove` unless triggered explicitly via keybinding.
    #[default]
    Off,
    /// Fast OS-native Trash (`/usr/bin/trash` on macOS 15+, `gio trash` / `trash-put` on Linux).
    Auto,
    /// macOS Finder AppleScript Trash (preserves Finder Put Back & system Trash sound).
    Finder,
}

impl NativeTrashBackend {
    /// Returns `true` when native Trash plugin routing is disabled.
    pub fn is_off(&self) -> bool {
        matches!(self, Self::Off)
    }

    /// Returns Yazi plugin arguments selecting this backend.
    pub fn plugin_args(&self) -> Vec<String> {
        match self {
            Self::Finder => vec!["--".to_owned(), "--backend=finder".to_owned()],
            Self::Auto | Self::Off => Vec::new(),
        }
    }
}

/// Glaza `[plugins]` settings in `~/.config/glaza/config.toml`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GlazaPluginsConfig {
    #[serde(default = "default_true", skip_serializing_if = "is_true")]
    pub enabled: bool,
    #[serde(default = "default_true", skip_serializing_if = "is_true")]
    pub run_previewers: bool,
    #[serde(default = "default_true", skip_serializing_if = "is_true")]
    pub run_spotters: bool,
    #[serde(default, skip_serializing_if = "NativeTrashBackend::is_off")]
    pub native_trash: NativeTrashBackend,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub disabled: Vec<String>,
}

impl Default for GlazaPluginsConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            run_previewers: true,
            run_spotters: true,
            native_trash: NativeTrashBackend::Off,
            disabled: Vec::new(),
        }
    }
}

impl GlazaPluginsConfig {
    /// Returns `true` when all `[plugins]` settings match their default values.
    pub fn is_default(&self) -> bool {
        self.enabled
            && self.run_previewers
            && self.run_spotters
            && self.native_trash.is_off()
            && self.disabled.is_empty()
    }
}

fn default_true() -> bool {
    true
}

fn is_true(v: &bool) -> bool {
    *v
}

/// Parses `package.toml` inside `yazi_dir`, returning `(plugin_deps, flavor_deps)`.
pub fn load_package_toml(yazi_dir: &Path) -> (Vec<YaziPackageDep>, Vec<YaziPackageDep>) {
    let path = yazi_dir.join("package.toml");
    let Ok(raw) = fs::read_to_string(path) else {
        return (Vec::new(), Vec::new());
    };
    let Ok(parsed) = toml::from_str::<RawPackageToml>(&raw) else {
        return (Vec::new(), Vec::new());
    };
    (parsed.plugin.deps, parsed.flavor.deps)
}

/// Scans `<yazi_dir>/plugins/*.yazi/` and inspects each plugin's `main.lua` capabilities.
pub fn discover_installed_plugins(
    yazi_dir: &Path,
    plugin_deps: &[YaziPackageDep],
) -> Vec<InstalledPlugin> {
    let mut dep_by_name: HashMap<String, String> = HashMap::new();
    for dep in plugin_deps {
        if let Some(pkg_name) = package_dep_plugin_name(&dep.use_repo) {
            dep_by_name.insert(pkg_name, dep.use_repo.clone());
        }
    }

    let plugins_dir = yazi_dir.join("plugins");
    let Ok(entries) = fs::read_dir(plugins_dir) else {
        return Vec::new();
    };

    let mut out = Vec::new();
    for entry in entries.flatten() {
        let p = entry.path();
        if !p.is_dir() {
            continue;
        }
        let Some(fname) = p.file_name().and_then(|s| s.to_str()) else {
            continue;
        };
        let Some(stem) = fname.strip_suffix(".yazi") else {
            continue;
        };
        let name = stem.to_owned();
        let package_use = dep_by_name.get(&name).cloned();

        let main_lua = p.join("main.lua");
        let lua_src = fs::read_to_string(&main_lua).ok();
        let has_main_lua = lua_src.is_some();
        let src = lua_src.as_deref().unwrap_or("");

        let has_entry = has_lua_method(src, "entry");
        let has_peek = has_lua_method(src, "peek");
        let has_spot = has_lua_method(src, "spot");
        let has_fetch = has_lua_method(src, "fetch");
        let has_preload = has_lua_method(src, "preload");
        let has_setup = has_lua_method(src, "setup");

        let summary = extract_plugin_summary(&p, src);

        out.push(InstalledPlugin {
            name,
            path: p,
            package_use,
            has_main_lua,
            has_entry,
            has_peek,
            has_spot,
            has_fetch,
            has_preload,
            has_setup,
            summary,
        });
    }

    out.sort_by(|a, b| a.name.cmp(&b.name));
    out
}

fn package_dep_plugin_name(use_repo: &str) -> Option<String> {
    if let Some((_, sub)) = use_repo.split_once(':') {
        let name = sub.trim().strip_suffix(".yazi").unwrap_or(sub.trim());
        if !name.is_empty() {
            return Some(name.to_owned());
        }
    }
    let last = use_repo.rsplit('/').next()?.trim();
    let stem = last.strip_suffix(".yazi").unwrap_or(last);
    (!stem.is_empty()).then(|| stem.to_owned())
}

fn has_lua_method(src: &str, name: &str) -> bool {
    let patterns = [
        format!(":{name}("),
        format!(":{name} ("),
        format!(".{name}("),
        format!(".{name} ="),
        format!(".{name}="),
        format!("{name} = function"),
        format!("{name}=function"),
    ];
    patterns.iter().any(|pat| src.contains(pat))
}

fn extract_plugin_summary(plugin_dir: &Path, lua_src: &str) -> Option<String> {
    for line in lua_src.lines().take(8) {
        let trimmed = line.trim();
        if let Some(comment) = trimmed.strip_prefix("--") {
            let text = comment.trim_start_matches(['-', '@', ' ']).trim();
            if !text.is_empty()
                && !text.starts_with("since ")
                && !text.starts_with("sync ")
                && !text.starts_with("diagnostic")
            {
                return Some(text.to_owned());
            }
        } else if !trimmed.is_empty() {
            break;
        }
    }
    let readme = plugin_dir.join("README.md");
    if let Ok(md) = fs::read_to_string(readme) {
        for line in md.lines().take(12) {
            let t = line.trim().trim_start_matches('#').trim();
            if !t.is_empty() && !t.starts_with("![") && !t.starts_with("[!") {
                return Some(t.to_owned());
            }
        }
    }
    None
}

/// Splits a shell-like command string into arguments while respecting single/double quotes and `\` escapes.
pub fn split_command_args(input: &str) -> Vec<String> {
    let mut args = Vec::new();
    let mut cur = String::new();
    let mut in_single = false;
    let mut in_double = false;
    let mut escaped = false;
    let mut has_token = false;

    for ch in input.chars() {
        if escaped {
            cur.push(ch);
            escaped = false;
            has_token = true;
            continue;
        }
        if ch == '\\' && !in_single {
            escaped = true;
            has_token = true;
            continue;
        }
        if ch == '\'' && !in_double {
            in_single = !in_single;
            has_token = true;
            continue;
        }
        if ch == '"' && !in_single {
            in_double = !in_double;
            has_token = true;
            continue;
        }
        if ch.is_whitespace() && !in_single && !in_double {
            if has_token {
                args.push(std::mem::take(&mut cur));
                has_token = false;
            }
            continue;
        }
        cur.push(ch);
        has_token = true;
    }

    if has_token {
        args.push(cur);
    }
    args
}

/// Parses a Yazi `shell` action string (`shell 'cmd' --block --confirm` or `shell --block -- 'cmd'`).
/// Returns `(script, block)`.
pub fn parse_yazi_shell_run(cmd: &str) -> Option<(String, bool)> {
    let trimmed = cmd.trim();
    if !trimmed.starts_with("shell") {
        return None;
    }
    let after_head = trimmed.strip_prefix("shell")?.trim_start();
    if after_head.is_empty() {
        return None;
    }

    // Legacy / canonical `-- script` form where `--` precedes the entire remaining command.
    if after_head.starts_with("--")
        && let Some((flags_part, script)) = after_head.split_once("-- ")
    {
        let block = flags_part.split_whitespace().any(|f| f == "--block");
        let s = script.trim();
        return (!s.is_empty()).then(|| (s.to_owned(), block));
    }

    let tokens = split_command_args(after_head);
    let mut block = false;
    let mut script_parts = Vec::new();
    let mut after_sep = false;

    for tok in tokens {
        if !after_sep && tok == "--" {
            after_sep = true;
            continue;
        }
        if !after_sep
            && matches!(
                tok.as_str(),
                "--block" | "--confirm" | "--orphan" | "--interactive"
            )
        {
            if tok == "--block" {
                block = true;
            }
            continue;
        }
        script_parts.push(tok);
    }

    if script_parts.is_empty() {
        return None;
    }
    Some((script_parts.join(" "), block))
}
