//! Loading, rendering, and opener-matching logic for Yazi config directories.

use crate::plugins::{
    InstalledPlugin, PluginConfig, PluginRule, RawPluginToml, discover_installed_plugins,
    load_package_toml,
};
use crate::types::{
    GlazaConfig, KeymapMgrSection, KeymapMode, OpenRule, OpenerRule, SUPPORTED_SORT_KEYS,
    YaziConfig, YaziKeyRule,
};
use serde::Deserialize;
use std::{
    collections::HashMap,
    env, fs,
    path::{Path, PathBuf},
};

#[derive(Debug, Default, Deserialize)]
struct RawYaziToml {
    #[serde(default)]
    mgr: RawMgrToml,
    #[serde(default)]
    preview: RawPreviewToml,
    #[serde(default)]
    opener: HashMap<String, Vec<OpenerRule>>,
    #[serde(default)]
    open: RawOpenToml,
    #[serde(default)]
    plugin: RawPluginToml,
}

#[derive(Debug, Default, Deserialize)]
struct RawMgrToml {
    ratio: Option<[u16; 3]>,
    sort_by: Option<String>,
    sort_sensitive: Option<bool>,
    sort_reverse: Option<bool>,
    sort_dir_first: Option<bool>,
    sort_translit: Option<bool>,
    linemode: Option<String>,
    show_hidden: Option<bool>,
    show_symlink: Option<bool>,
    scrolloff: Option<usize>,
}

#[derive(Debug, Default, Deserialize)]
struct RawPreviewToml {
    max_width: Option<u32>,
    max_height: Option<u32>,
    tab_size: Option<usize>,
}

#[derive(Debug, Default, Deserialize)]
struct RawOpenToml {
    rules: Option<Vec<OpenRule>>,
    #[serde(default)]
    prepend_rules: Vec<OpenRule>,
    #[serde(default)]
    append_rules: Vec<OpenRule>,
}

#[derive(Debug, Default, Deserialize)]
struct RawKeymapToml {
    #[serde(default, alias = "manager")]
    mgr: KeymapMgrSection,
}

impl YaziConfig {
    /// Discovers the user's Yazi config directory from environment variables and loads it.
    pub fn load_from_env() -> Self {
        let Some(dir) = discover_yazi_config_dir() else {
            return Self::default();
        };
        Self::load_from_dir(&dir)
    }

    /// Loads `yazi.toml` and `keymap.toml` from `dir`, falling back to defaults on missing or invalid files.
    pub fn load_from_dir(dir: &Path) -> Self {
        let mut cfg = Self {
            config_dir: Some(dir.to_path_buf()),
            ..Self::default()
        };

        let yazi_path = dir.join("yazi.toml");
        if let Ok(raw) = fs::read_to_string(&yazi_path)
            && let Ok(parsed) = toml::from_str::<RawYaziToml>(&raw)
        {
            if let Some(ratio) = parsed.mgr.ratio {
                cfg.mgr.ratio = ratio;
            }
            if let Some(sort_by) = parsed.mgr.sort_by
                && SUPPORTED_SORT_KEYS.contains(&sort_by.as_str())
            {
                cfg.mgr.sort_by = sort_by;
            }
            if let Some(v) = parsed.mgr.sort_sensitive {
                cfg.mgr.sort_sensitive = v;
            }
            if let Some(v) = parsed.mgr.sort_reverse {
                cfg.mgr.sort_reverse = v;
            }
            if let Some(v) = parsed.mgr.sort_dir_first {
                cfg.mgr.sort_dir_first = v;
            }
            if let Some(v) = parsed.mgr.sort_translit {
                cfg.mgr.sort_translit = v;
            }
            if let Some(v) = parsed.mgr.linemode
                && !v.trim().is_empty()
            {
                cfg.mgr.linemode = v;
            }
            if let Some(v) = parsed.mgr.show_hidden {
                cfg.mgr.show_hidden = v;
            }
            if let Some(v) = parsed.mgr.show_symlink {
                cfg.mgr.show_symlink = v;
            }
            if let Some(v) = parsed.mgr.scrolloff {
                cfg.mgr.scrolloff = v;
            }

            if let Some(v) = parsed.preview.max_width {
                cfg.preview.max_width = v.max(200);
            }
            if let Some(v) = parsed.preview.max_height {
                cfg.preview.max_height = v.max(200);
            }
            if let Some(v) = parsed.preview.tab_size {
                cfg.preview.tab_size = v.clamp(1, 16);
            }

            cfg.openers = parsed.opener;
            let mut rules = parsed.open.prepend_rules;
            if let Some(base) = parsed.open.rules {
                rules.extend(base);
            }
            rules.extend(parsed.open.append_rules);
            cfg.open_rules = rules;
            cfg.plugin = PluginConfig::from_raw(parsed.plugin);
        }

        let keymap_path = dir.join("keymap.toml");
        if let Ok(raw) = fs::read_to_string(&keymap_path)
            && let Ok(parsed) = toml::from_str::<RawKeymapToml>(&raw)
        {
            cfg.keymap_mgr = parsed.mgr;
        }

        cfg.has_init_lua = dir.join("init.lua").is_file();
        let (plugin_deps, flavor_deps) = load_package_toml(dir);
        cfg.installed_plugins = discover_installed_plugins(dir, &plugin_deps);
        cfg.plugin_deps = plugin_deps;
        cfg.flavor_deps = flavor_deps;

        cfg
    }

    /// Serializes the runtime `[mgr]` settings and active `[plugin]` fetchers as a `yazi.toml` string.
    pub fn to_runtime_yazi_toml(&self) -> String {
        let m = &self.mgr;
        let linemode = escape_toml_str(&m.linemode);
        let sort_by = escape_toml_str(&m.sort_by);
        let mut out = format!(
            "[mgr]\n\
ratio = [{}, {}, {}]\n\
sort_by = \"{sort_by}\"\n\
sort_sensitive = {}\n\
sort_reverse = {}\n\
sort_dir_first = {}\n\
sort_translit = {}\n\
linemode = \"{linemode}\"\n\
show_hidden = {}\n\
show_symlink = {}\n\
scrolloff = {}\n\
\n\
[plugin]\n\
preloaders = []\n\
previewers = []\n",
            m.ratio[0],
            m.ratio[1],
            m.ratio[2],
            m.sort_sensitive,
            m.sort_reverse,
            m.sort_dir_first,
            m.sort_translit,
            m.show_hidden,
            m.show_symlink,
            m.scrolloff,
        );

        if !self.plugins_enabled {
            out.push_str("fetchers = []\n");
            return out;
        }

        let filter_rules = |rules: &[PluginRule]| -> Vec<String> {
            rules
                .iter()
                .filter(|r| r.matches_current_os() && self.is_plugin_enabled(r.plugin_name()))
                .map(PluginRule::to_inline_toml)
                .collect()
        };

        if let Some(raw) = &self.plugin.raw_fetchers {
            let items = filter_rules(raw);
            out.push_str(&format!("fetchers = [{}]\n", items.join(", ")));
        }
        let prepend = filter_rules(&self.plugin.prepend_fetchers);
        if !prepend.is_empty() {
            out.push_str(&format!("prepend_fetchers = [{}]\n", prepend.join(", ")));
        }
        let append = filter_rules(&self.plugin.append_fetchers);
        if !append.is_empty() {
            out.push_str(&format!("append_fetchers = [{}]\n", append.join(", ")));
        }
        out
    }

    /// Returns `true` when plugin `name` is enabled in Glaza.
    pub fn is_plugin_enabled(&self, name: &str) -> bool {
        self.plugins_enabled && !self.disabled_plugins.iter().any(|d| d == name)
    }

    /// Looks up an installed `<name>.yazi` plugin by name.
    pub fn installed_plugin(&self, name: &str) -> Option<&InstalledPlugin> {
        self.installed_plugins.iter().find(|p| p.name == name)
    }

    /// Returns the first enabled, installed Yazi previewer plugin matching `path`/`is_dir`/`mime`.
    pub fn matching_previewer_for(
        &self,
        path: &Path,
        is_dir: bool,
        mime: Option<&str>,
    ) -> Option<&PluginRule> {
        if !self.plugins_enabled || !self.run_plugin_previewers {
            return None;
        }
        self.plugin.previewers.iter().find(|rule| {
            let name = rule.plugin_name();
            self.is_plugin_enabled(name)
                && self.installed_plugin(name).is_some_and(|p| p.has_peek)
                && rule.matches_entry(path, is_dir, mime)
        })
    }

    /// Returns the first enabled, installed Yazi spotter plugin matching `path`/`is_dir`/`mime`.
    pub fn matching_spotter_for(
        &self,
        path: &Path,
        is_dir: bool,
        mime: Option<&str>,
    ) -> Option<&PluginRule> {
        if !self.plugins_enabled || !self.run_plugin_spotters {
            return None;
        }
        self.plugin.spotters.iter().find(|rule| {
            let name = rule.plugin_name();
            self.is_plugin_enabled(name)
                && self.installed_plugin(name).is_some_and(|p| p.has_spot)
                && rule.matches_entry(path, is_dir, mime)
        })
    }

    /// Returns `(group, OpenerRule)` pairs matching `path` for the current OS.
    pub fn matching_openers_for_path(&self, path: &Path, is_dir: bool) -> Vec<(String, OpenerRule)> {
        let mut group_order = Vec::new();
        let file_name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
        let path_str = path.to_string_lossy();

        for rule in &self.open_rules {
            let pat = rule.url.as_deref().or(rule.name.as_deref());
            let matched = if let Some(p) = pat {
                if let Some(stripped) = p.strip_suffix('/') {
                    is_dir && (glob_match(stripped, file_name) || glob_match(p, &path_str))
                } else {
                    glob_match(p, file_name) || glob_match(p, &path_str)
                }
            } else {
                rule.mime
                    .as_deref()
                    .is_some_and(|m| m == "*" || m == "*/*" || (is_dir && m == "inode/directory"))
            };
            if matched {
                for g in &rule.use_openers {
                    if !group_order.contains(g) {
                        group_order.push(g.clone());
                    }
                }
            }
        }

        // Fallback: if no explicit [open] rule matched, include common user openers such as "edit"/"open".
        if group_order.is_empty() {
            for preferred in ["open", "edit", "reveal"] {
                if self.openers.contains_key(preferred) {
                    group_order.push(preferred.to_owned());
                }
            }
            let mut rest: Vec<String> = self
                .openers
                .keys()
                .filter(|k| !group_order.contains(k))
                .cloned()
                .collect();
            rest.sort();
            group_order.extend(rest);
        }

        let mut out = Vec::new();
        for group in group_order {
            if let Some(rules) = self.openers.get(&group) {
                for r in rules {
                    if r.matches_current_os() {
                        out.push((group.clone(), r.clone()));
                    }
                }
            }
        }
        out
    }

    /// Returns a copy of this Yazi config with any explicit Glaza `[mgr]`/`[preview]` overrides layered on top.
    pub fn merged_with_glaza(&self, glaza: &GlazaConfig) -> Self {
        let mut out = self.clone();
        if let Some(ratio) = glaza.mgr.ratio {
            out.mgr.ratio = ratio;
        }
        if let Some(ref sort_by) = glaza.mgr.sort_by
            && SUPPORTED_SORT_KEYS.contains(&sort_by.as_str())
        {
            out.mgr.sort_by = sort_by.clone();
        }
        if let Some(v) = glaza.mgr.sort_sensitive {
            out.mgr.sort_sensitive = v;
        }
        if let Some(v) = glaza.mgr.sort_reverse {
            out.mgr.sort_reverse = v;
        }
        if let Some(v) = glaza.mgr.sort_dir_first {
            out.mgr.sort_dir_first = v;
        }
        if let Some(v) = glaza.mgr.sort_translit {
            out.mgr.sort_translit = v;
        }
        if let Some(ref v) = glaza.mgr.linemode
            && !v.trim().is_empty()
        {
            out.mgr.linemode = v.clone();
        }
        if let Some(v) = glaza.mgr.show_hidden {
            out.mgr.show_hidden = v;
        }
        if let Some(v) = glaza.mgr.show_symlink {
            out.mgr.show_symlink = v;
        }
        if let Some(v) = glaza.mgr.scrolloff {
            out.mgr.scrolloff = v;
        }
        if let Some(v) = glaza.preview.max_width {
            out.preview.max_width = v.max(200);
        }
        if let Some(v) = glaza.preview.max_height {
            out.preview.max_height = v.max(200);
        }
        if let Some(v) = glaza.preview.tab_size {
            out.preview.tab_size = v.clamp(1, 16);
        }
        out.plugins_enabled = glaza.plugins.enabled;
        out.run_plugin_previewers = glaza.plugins.run_previewers;
        out.run_plugin_spotters = glaza.plugins.run_spotters;
        out.disabled_plugins = glaza.plugins.disabled.clone();
        out
    }

    /// Updates a single key inside `[mgr]` or `[preview]` of `<config_dir>/yazi.toml`, preserving comments.
    pub fn upsert_yazi_toml_key(
        &self,
        section: &str,
        key: &str,
        value_toml: &str,
    ) -> Result<(), String> {
        let dir = self
            .config_dir
            .as_ref()
            .ok_or_else(|| "Yazi config directory could not be resolved".to_owned())?;
        let path = dir.join("yazi.toml");
        let existing = fs::read_to_string(&path).unwrap_or_default();
        let updated = upsert_toml_key(&existing, section, key, value_toml);
        validate_toml_str(&updated)?;
        fs::create_dir_all(dir).map_err(|e| format!("Cannot create {}: {e}", dir.display()))?;
        fs::write(&path, updated).map_err(|e| format!("Cannot write {}: {e}", path.display()))
    }
}

/// Validates that `raw` parses as valid TOML, returning a human-readable error on failure.
pub fn validate_toml_str(raw: &str) -> Result<(), String> {
    toml::from_str::<toml::Value>(raw)
        .map(|_| ())
        .map_err(|e| format!("{e}"))
}

/// Inserts or updates `key = value_toml` inside `[section]` while preserving comments and other sections.
pub fn upsert_toml_key(raw: &str, section: &str, key: &str, value_toml: &str) -> String {
    let mut lines: Vec<String> = if raw.is_empty() {
        Vec::new()
    } else {
        raw.lines().map(str::to_owned).collect()
    };

    let target_header = format!("[{section}]");
    let mut section_start: Option<usize> = None;
    let mut section_end: usize = lines.len();

    for (idx, line) in lines.iter().enumerate() {
        let trimmed = line.trim();
        if trimmed.starts_with('[') && !trimmed.starts_with("[[") {
            let header = trimmed.split('#').next().unwrap_or("").trim();
            if section_start.is_none() {
                if header == target_header {
                    section_start = Some(idx);
                }
            } else {
                section_end = idx;
                break;
            }
        }
    }

    let new_line = format!("{key} = {value_toml}");

    if let Some(start) = section_start {
        for idx in (start + 1)..section_end {
            let trimmed = lines[idx].trim();
            if trimmed.is_empty() || trimmed.starts_with('#') {
                continue;
            }
            if let Some((lhs, _)) = trimmed.split_once('=')
                && lhs.trim() == key
            {
                lines[idx] = new_line;
                return finish_toml_lines(lines);
            }
        }
        // Insert right before trailing blank lines at the end of the section.
        let mut insert_at = section_end;
        while insert_at > start + 1 && lines[insert_at - 1].trim().is_empty() {
            insert_at -= 1;
        }
        lines.insert(insert_at, new_line);
        return finish_toml_lines(lines);
    }

    if !lines.is_empty() && !lines.last().is_some_and(|l| l.trim().is_empty()) {
        lines.push(String::new());
    }
    lines.push(target_header);
    lines.push(new_line);
    finish_toml_lines(lines)
}

fn finish_toml_lines(lines: Vec<String>) -> String {
    let mut out = lines.join("\n");
    if !out.ends_with('\n') {
        out.push('\n');
    }
    out
}

impl GlazaConfig {
    /// Discovers Glaza's configuration directory from environment variables and loads existing TOML files.
    pub fn load_from_env() -> Self {
        let Some(dir) = discover_glaza_config_dir() else {
            return Self::default();
        };
        Self::load_from_dir(&dir)
    }

    /// Loads `config.toml` and `keymap.toml` from `dir` without creating any files on disk.
    pub fn load_from_dir(dir: &Path) -> Self {
        let mut cfg = Self {
            config_dir: Some(dir.to_path_buf()),
            ..Self::default()
        };

        let config_path = dir.join("config.toml");
        if let Ok(raw) = fs::read_to_string(&config_path)
            && let Ok(mut parsed) = toml::from_str::<GlazaConfig>(&raw)
        {
            parsed.config_dir = Some(dir.to_path_buf());
            cfg = parsed;
        }

        let keymap_path = dir.join("keymap.toml");
        if let Ok(raw) = fs::read_to_string(&keymap_path)
            && let Ok(parsed) = toml::from_str::<RawKeymapToml>(&raw)
        {
            cfg.keymap_mgr = parsed.mgr;
        }

        cfg
    }

    /// Returns `true` when no non-default Glaza settings are configured.
    pub fn is_config_empty(&self) -> bool {
        self.ui.is_empty()
            && self.keymap.mode == KeymapMode::default()
            && self.mgr.is_empty()
            && self.preview.is_empty()
            && self.plugins.is_default()
            && self.toolbar.is_default()
    }

    /// Renders `config.toml` as a clean, documented TOML string.
    pub fn to_config_toml_string(&self) -> String {
        let header = "# Glaza overlay configuration — base settings come from ~/.config/yazi/\n\n";
        let body = toml::to_string_pretty(self).unwrap_or_default();
        format!("{header}{body}")
    }

    /// Persists `config.toml` inside `config_dir` (removing it if all settings match defaults).
    pub fn save_config_toml(&self) {
        let Some(dir) = &self.config_dir else {
            return;
        };
        let path = dir.join("config.toml");
        if self.is_config_empty() {
            if path.is_file() {
                let _ = fs::remove_file(&path);
            }
            return;
        }
        let _ = fs::create_dir_all(dir);
        let _ = fs::write(path, self.to_config_toml_string());
    }

    /// Persists `keymap_mgr` to `config_dir/keymap.toml` in Yazi-compatible TOML format.
    pub fn save_keymap_toml(&self) {
        let Some(dir) = &self.config_dir else {
            return;
        };
        save_keymap_mgr_toml(dir, &self.keymap_mgr);
    }
}

/// Writes `mgr` to `dir/keymap.toml` in Yazi TOML format, removing the file if empty.
pub fn save_keymap_mgr_toml(dir: &Path, mgr: &KeymapMgrSection) {
    let path = dir.join("keymap.toml");
    if mgr.is_empty() {
        if path.is_file() {
            let _ = fs::remove_file(&path);
        }
        return;
    }
    let _ = fs::create_dir_all(dir);
    let _ = fs::write(path, format_keymap_toml(mgr));
}

/// Formats a [`KeymapMgrSection`] as Yazi-compatible `keymap.toml` TOML text.
pub fn format_keymap_toml(mgr: &KeymapMgrSection) -> String {
    let mut lines = vec![
        "# Glaza keymap overlay — Yazi keymap.toml format".to_owned(),
        "# Layered on top of ~/.config/yazi/keymap.toml".to_owned(),
        String::new(),
    ];
    if let Some(full) = &mgr.keymap {
        for rule in full {
            push_keymap_rule(&mut lines, "mgr.keymap", rule);
        }
    }
    for rule in &mgr.prepend_keymap {
        push_keymap_rule(&mut lines, "mgr.prepend_keymap", rule);
    }
    for rule in &mgr.append_keymap {
        push_keymap_rule(&mut lines, "mgr.append_keymap", rule);
    }
    lines.join("\n")
}

fn push_keymap_rule(lines: &mut Vec<String>, table: &str, rule: &YaziKeyRule) {
    lines.push(format!("[[{table}]]"));
    lines.push(format!("on   = {}", format_toml_str_or_array(&rule.on)));
    lines.push(format!("run  = {}", format_toml_str_or_array(&rule.run)));
    if let Some(desc) = &rule.desc
        && !desc.is_empty()
    {
        lines.push(format!("desc = \"{}\"", escape_toml_str(desc)));
    }
    if let Some(for_os) = &rule.for_os
        && !for_os.is_empty()
    {
        lines.push(format!("for  = \"{}\"", escape_toml_str(for_os)));
    }
    lines.push(String::new());
}

fn format_toml_str_or_array(items: &[String]) -> String {
    if items.len() == 1 {
        format!("\"{}\"", escape_toml_str(&items[0]))
    } else {
        let quoted: Vec<String> = items
            .iter()
            .map(|s| format!("\"{}\"", escape_toml_str(s)))
            .collect();
        format!("[ {} ]", quoted.join(", "))
    }
}

/// Resolves Glaza's configuration directory from `GLAZA_CONFIG_HOME`, `XDG_CONFIG_HOME`, or `HOME`.
pub fn discover_glaza_config_dir() -> Option<PathBuf> {
    if let Some(p) = env::var_os("GLAZA_CONFIG_HOME").filter(|v| !v.is_empty()) {
        return Some(PathBuf::from(p));
    }
    if let Some(xdg) = env::var_os("XDG_CONFIG_HOME").filter(|v| !v.is_empty()) {
        return Some(PathBuf::from(xdg).join("glaza"));
    }
    env::var_os("HOME").map(|h| PathBuf::from(h).join(".config/glaza"))
}

/// Resolves the Yazi configuration directory from `YAZI_CONFIG_HOME`, `XDG_CONFIG_HOME`, or `HOME`.
pub fn discover_yazi_config_dir() -> Option<PathBuf> {
    if let Some(p) = env::var_os("YAZI_CONFIG_HOME").filter(|v| !v.is_empty()) {
        return Some(PathBuf::from(p));
    }
    if let Some(xdg) = env::var_os("XDG_CONFIG_HOME").filter(|v| !v.is_empty()) {
        return Some(PathBuf::from(xdg).join("yazi"));
    }
    env::var_os("HOME").map(|h| PathBuf::from(h).join(".config/yazi"))
}

/// Matches `text` against a glob `pattern` supporting `*`, `?`, `{a,b}` braces, and ASCII case-insensitive literals.
pub fn glob_match(pattern: &str, text: &str) -> bool {
    if let Some(open) = pattern.find('{')
        && let Some(rel_close) = pattern[open + 1..].find('}')
    {
        let close = open + 1 + rel_close;
        let prefix = &pattern[..open];
        let body = &pattern[open + 1..close];
        let suffix = &pattern[close + 1..];
        if !body.contains('{') {
            return body
                .split(',')
                .any(|alt| glob_match(&format!("{prefix}{alt}{suffix}"), text));
        }
    }

    let p: Vec<char> = pattern.chars().collect();
    let t: Vec<char> = text.chars().collect();
    let mut dp = vec![vec![false; t.len() + 1]; p.len() + 1];
    dp[0][0] = true;
    for i in 1..=p.len() {
        if p[i - 1] == '*' {
            dp[i][0] = dp[i - 1][0];
        }
    }
    for i in 1..=p.len() {
        for j in 1..=t.len() {
            dp[i][j] = match p[i - 1] {
                '*' => dp[i - 1][j] || dp[i][j - 1],
                '?' => dp[i - 1][j - 1],
                c => dp[i - 1][j - 1] && c.eq_ignore_ascii_case(&t[j - 1]),
            };
        }
    }
    dp[p.len()][t.len()]
}

/// Escapes backslashes and double quotes for embedding inside a TOML basic string.
pub fn escape_toml_str(s: &str) -> String {
    s.replace('\\', "\\\\").replace('"', "\\\"")
}

pub(crate) fn deserialize_string_or_vec<'de, D>(deserializer: D) -> Result<Vec<String>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum StringOrVec {
        Single(String),
        Multi(Vec<String>),
    }

    match StringOrVec::deserialize(deserializer)? {
        StringOrVec::Single(s) => Ok(vec![s]),
        StringOrVec::Multi(v) => Ok(v),
    }
}
