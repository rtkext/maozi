//! Dynamic disk discovery and idempotent installer for third-party Yazi plugins.

use crate::loader::{discover_yazi_config_dir, escape_toml_str, validate_toml_str};
use crate::types::YaziConfig;
use serde::Deserialize;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::{env, fs};

/// Descriptor for a discovered third-party `<name>.yazi` plugin directory.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BundledPlugin {
    pub name: String,
    pub description: String,
    pub source_dir: PathBuf,
    pub init_snippet_path: Option<PathBuf>,
    pub default_key_on: Option<String>,
    pub default_key_run: String,
    pub default_key_desc: String,
}

/// Optional `maozi.toml` metadata inside a `<name>.yazi` directory.
#[derive(Debug, Default, Deserialize)]
struct BundledPluginManifest {
    #[serde(default)]
    description: Option<String>,
    #[serde(default)]
    default_key_on: Option<String>,
    #[serde(default)]
    default_key_run: Option<String>,
    #[serde(default)]
    default_key_desc: Option<String>,
    #[serde(default)]
    init_snippet: Option<String>,
}

/// Summary of files updated when installing a [`BundledPlugin`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BundledInstallReport {
    pub plugin_name: String,
    pub plugin_dir: String,
    pub updated_init_lua: bool,
    pub added_keymap: bool,
}

/// Returns candidate root directories searched for `third-party/yazi-plugins/*.yazi`.
pub fn discover_bundled_plugin_roots() -> Vec<PathBuf> {
    let mut candidates = Vec::new();
    if let Some(env_dir) = env::var_os("MAOZI_PLUGINS_DIR")
        && !env_dir.is_empty()
    {
        candidates.push(PathBuf::from(env_dir));
    }
    if let Ok(exe) = env::current_exe()
        && let Some(exe_dir) = exe.parent()
    {
        candidates.push(exe_dir.join("third-party").join("yazi-plugins"));
        candidates.push(
            exe_dir
                .join("..")
                .join("Resources")
                .join("third-party")
                .join("yazi-plugins"),
        );
        candidates.push(
            exe_dir
                .join("..")
                .join("share")
                .join("maozi")
                .join("third-party")
                .join("yazi-plugins"),
        );
    }
    if let Ok(cwd) = env::current_dir() {
        candidates.push(cwd.join("third-party").join("yazi-plugins"));
    }
    if let Some(manifest_dir) = option_env!("CARGO_MANIFEST_DIR") {
        candidates.push(
            Path::new(manifest_dir)
                .join("..")
                .join("..")
                .join("third-party")
                .join("yazi-plugins"),
        );
    }

    let mut seen = HashSet::new();
    let mut roots = Vec::new();
    for dir in candidates {
        if !dir.is_dir() {
            continue;
        }
        let key = fs::canonicalize(&dir).unwrap_or_else(|_| dir.clone());
        if seen.insert(key) {
            roots.push(dir);
        }
    }
    roots
}

/// Dynamically discovers all valid `*.yazi` plugins across standard plugin roots.
pub fn discover_bundled_plugins() -> Vec<BundledPlugin> {
    discover_bundled_plugins_from_dirs(&discover_bundled_plugin_roots())
}

/// Dynamically discovers `*.yazi` plugins from the given search roots (first match wins).
pub fn discover_bundled_plugins_from_dirs(roots: &[PathBuf]) -> Vec<BundledPlugin> {
    let mut seen_names = HashSet::new();
    let mut plugins = Vec::new();

    for root in roots {
        let Ok(entries) = fs::read_dir(root) else {
            continue;
        };
        let mut dirs: Vec<PathBuf> = entries
            .filter_map(Result::ok)
            .map(|e| e.path())
            .filter(|p| p.is_dir())
            .collect();
        dirs.sort();

        for dir in dirs {
            let Some(file_name) = dir.file_name().and_then(|s| s.to_str()) else {
                continue;
            };
            let Some(name) = file_name.strip_suffix(".yazi") else {
                continue;
            };
            if name.is_empty() || !dir.join("main.lua").is_file() {
                continue;
            }
            if !seen_names.insert(name.to_owned()) {
                continue;
            }
            plugins.push(load_bundled_plugin_dir(name, &dir));
        }
    }

    plugins.sort_by(|a, b| a.name.cmp(&b.name));
    plugins
}

fn load_bundled_plugin_dir(name: &str, dir: &Path) -> BundledPlugin {
    let manifest_path = dir.join("maozi.toml");
    let manifest: BundledPluginManifest = fs::read_to_string(&manifest_path)
        .ok()
        .and_then(|raw| toml::from_str(&raw).ok())
        .unwrap_or_default();

    let description = manifest
        .description
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty())
        .or_else(|| infer_description_from_dir(dir))
        .unwrap_or_else(|| "Third-party Yazi plugin".to_owned());

    let init_snippet_path = resolve_init_snippet_path(dir, manifest.init_snippet.as_deref());
    let default_key_on = manifest
        .default_key_on
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty());
    let default_key_run = manifest
        .default_key_run
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| format!("plugin {name}"));
    let default_key_desc = manifest
        .default_key_desc
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| format!("Run {name} plugin"));

    BundledPlugin {
        name: name.to_owned(),
        description,
        source_dir: dir.to_path_buf(),
        init_snippet_path,
        default_key_on,
        default_key_run,
        default_key_desc,
    }
}

fn resolve_init_snippet_path(dir: &Path, explicit: Option<&str>) -> Option<PathBuf> {
    if let Some(rel) = explicit.map(str::trim).filter(|s| !s.is_empty()) {
        let candidate = dir.join(rel);
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    for default_name in ["init_snippet.lua", "init.lua"] {
        let candidate = dir.join(default_name);
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    None
}

fn infer_description_from_dir(dir: &Path) -> Option<String> {
    if let Ok(readme) = fs::read_to_string(dir.join("README.md")) {
        for line in readme.lines().map(str::trim) {
            if !line.is_empty() && !line.starts_with('#') && !line.starts_with("```") {
                return Some(line.to_owned());
            }
        }
    }
    if let Ok(main_lua) = fs::read_to_string(dir.join("main.lua")) {
        for line in main_lua.lines().take(6).map(str::trim) {
            if let Some(comment) = line.strip_prefix("--") {
                let text = comment.trim();
                if !text.is_empty() && !text.starts_with('@') {
                    return Some(text.to_owned());
                }
            }
        }
    }
    None
}

/// Looks up a discovered bundled plugin by name.
pub fn find_bundled_plugin(name: &str) -> Option<BundledPlugin> {
    discover_bundled_plugins()
        .into_iter()
        .find(|p| p.name == name)
}

/// Returns `true` if `name` is installed under `<yazi_dir>/plugins/<name>.yazi/main.lua`.
pub fn is_bundled_plugin_installed_in(yazi_dir: &Path, name: &str) -> bool {
    yazi_dir
        .join("plugins")
        .join(format!("{name}.yazi"))
        .join("main.lua")
        .is_file()
}

/// Installs the named discovered plugin into the user's discovered Yazi config directory.
pub fn install_bundled_plugin(name: &str, bind_key: bool) -> Result<BundledInstallReport, String> {
    let yazi_dir = discover_yazi_config_dir()
        .ok_or_else(|| "Could not determine Yazi config directory".to_owned())?;
    install_bundled_plugin_to(&yazi_dir, name, bind_key)
}

/// Installs all discovered third-party plugins into the user's discovered Yazi config directory.
pub fn install_all_bundled_plugins(bind_key: bool) -> Result<Vec<BundledInstallReport>, String> {
    let yazi_dir = discover_yazi_config_dir()
        .ok_or_else(|| "Could not determine Yazi config directory".to_owned())?;
    let plugins = discover_bundled_plugins();
    let mut reports = Vec::with_capacity(plugins.len());
    for plug in &plugins {
        reports.push(install_plugin_from_source_to(&yazi_dir, plug, bind_key)?);
    }
    Ok(reports)
}

/// Installs discovered plugin `name` into `yazi_dir`, wiring optional `init.lua` and `keymap.toml`.
pub fn install_bundled_plugin_to(
    yazi_dir: &Path,
    name: &str,
    bind_key: bool,
) -> Result<BundledInstallReport, String> {
    let plug = find_bundled_plugin(name).ok_or_else(|| {
        format!(
            "Bundled plugin '{name}' not found (checked MAOZI_PLUGINS_DIR / third-party/yazi-plugins)"
        )
    })?;
    install_plugin_from_source_to(yazi_dir, &plug, bind_key)
}

/// Installs `plug` from its `source_dir` into `yazi_dir`, wiring optional `init.lua` and `keymap.toml`.
pub fn install_plugin_from_source_to(
    yazi_dir: &Path,
    plug: &BundledPlugin,
    bind_key: bool,
) -> Result<BundledInstallReport, String> {
    let plugin_dir = yazi_dir.join("plugins").join(format!("{}.yazi", plug.name));
    fs::create_dir_all(&plugin_dir)
        .map_err(|e| format!("Cannot create {}: {e}", plugin_dir.display()))?;
    copy_plugin_files_recursive(&plug.source_dir, &plugin_dir, true)?;

    let mut updated_init_lua = false;
    if let Some(snippet_path) = &plug.init_snippet_path {
        let snippet = fs::read_to_string(snippet_path)
            .map_err(|e| format!("Cannot read {}: {e}", snippet_path.display()))?;
        let init_path = yazi_dir.join("init.lua");
        let existing = fs::read_to_string(&init_path).unwrap_or_default();
        let next_init = upsert_marked_init_block(&existing, &plug.name, &snippet);
        if next_init != existing {
            fs::write(&init_path, next_init)
                .map_err(|e| format!("Cannot write {}: {e}", init_path.display()))?;
            updated_init_lua = true;
        }
    }

    let mut added_keymap = false;
    if bind_key && let Some(on_key) = plug.default_key_on.as_deref() {
        let existing_cfg = YaziConfig::load_from_dir(yazi_dir);
        let already_bound = existing_cfg
            .keymap_mgr
            .prepend_keymap
            .iter()
            .chain(existing_cfg.keymap_mgr.append_keymap.iter())
            .chain(existing_cfg.keymap_mgr.keymap.iter().flatten())
            .any(|rule| {
                rule.run.iter().any(|r| {
                    let trimmed = r.trim();
                    trimmed == plug.default_key_run
                        || trimmed.starts_with(&format!("{} ", plug.default_key_run))
                })
            });

        if !already_bound {
            let keymap_path = yazi_dir.join("keymap.toml");
            let existing = fs::read_to_string(&keymap_path).unwrap_or_default();
            let updated = insert_prepend_keymap_rule(
                &existing,
                on_key,
                &plug.default_key_run,
                &plug.default_key_desc,
            );
            validate_toml_str(&updated)?;
            fs::write(&keymap_path, updated)
                .map_err(|e| format!("Cannot write {}: {e}", keymap_path.display()))?;
            added_keymap = true;
        }
    }

    Ok(BundledInstallReport {
        plugin_name: plug.name.clone(),
        plugin_dir: plugin_dir.to_string_lossy().into_owned(),
        updated_init_lua,
        added_keymap,
    })
}

fn copy_plugin_files_recursive(src: &Path, dst: &Path, is_root: bool) -> Result<(), String> {
    let entries =
        fs::read_dir(src).map_err(|e| format!("Cannot read {}: {e}", src.display()))?;
    for entry in entries.filter_map(Result::ok) {
        let path = entry.path();
        let Some(name) = entry.file_name().to_str().map(str::to_owned) else {
            continue;
        };
        if is_root && matches!(name.as_str(), "maozi.toml" | "init_snippet.lua") {
            continue;
        }
        let target = dst.join(&name);
        if path.is_dir() {
            fs::create_dir_all(&target)
                .map_err(|e| format!("Cannot create {}: {e}", target.display()))?;
            copy_plugin_files_recursive(&path, &target, false)?;
        } else if path.is_file() {
            fs::copy(&path, &target).map_err(|e| {
                format!(
                    "Cannot copy {} -> {}: {e}",
                    path.display(),
                    target.display()
                )
            })?;
        }
    }
    Ok(())
}

fn upsert_marked_init_block(existing: &str, name: &str, snippet: &str) -> String {
    let start_marker = format!("-- >>> maozi:{name} >>>");
    let end_marker = format!("-- <<< maozi:{name} <<<");
    let block = format!("{start_marker}\n{}\n{end_marker}", snippet.trim());

    if let Some(start_idx) = existing.find(&start_marker)
        && let Some(end_rel) = existing[start_idx..].find(&end_marker)
    {
        let end_idx = start_idx + end_rel + end_marker.len();
        let mut out = String::with_capacity(existing.len() + block.len());
        out.push_str(&existing[..start_idx]);
        out.push_str(&block);
        out.push_str(&existing[end_idx..]);
        if !out.ends_with('\n') {
            out.push('\n');
        }
        return out;
    }

    let mut out = existing.trim_end().to_owned();
    if !out.is_empty() {
        out.push_str("\n\n");
    }
    out.push_str(&block);
    out.push('\n');
    out
}

fn insert_prepend_keymap_rule(existing: &str, on: &str, run: &str, desc: &str) -> String {
    let inline_entry = format!(
        "  {{ on = \"{}\", run = \"{}\", desc = \"{}\" }},",
        escape_toml_str(on),
        escape_toml_str(run),
        escape_toml_str(desc),
    );

    let mut lines: Vec<String> = if existing.is_empty() {
        Vec::new()
    } else {
        existing.lines().map(str::to_owned).collect()
    };

    // If `[mgr]` has `prepend_keymap = [ ... ]`, insert cleanly before the closing `]`.
    let mut in_mgr = false;
    let mut in_prepend_arr = false;
    for idx in 0..lines.len() {
        let trimmed = lines[idx].trim();
        if trimmed.starts_with('[') && !trimmed.starts_with("[[") {
            let hdr = trimmed.split('#').next().unwrap_or("").trim();
            in_mgr = hdr == "[mgr]" || hdr == "[manager]";
            in_prepend_arr = false;
            continue;
        }
        if in_mgr && !in_prepend_arr && trimmed.starts_with("prepend_keymap") && trimmed.contains('[')
        {
            if trimmed.contains(']') {
                // Single-line array e.g. `prepend_keymap = []`
                let before_close = lines[idx].rsplit_once(']');
                if let Some((left, right)) = before_close {
                    let left_trim = left.trim_end();
                    let new_block = if left_trim.ends_with('[') {
                        format!("{left}\n{inline_entry}\n]{right}")
                    } else {
                        format!("{left_trim},\n{inline_entry}\n]{right}")
                    };
                    lines[idx] = new_block;
                    let mut out = lines.join("\n");
                    if !out.ends_with('\n') {
                        out.push('\n');
                    }
                    return out;
                }
            } else {
                in_prepend_arr = true;
            }
            continue;
        }
        if in_prepend_arr && trimmed.starts_with(']') {
            lines.insert(idx, inline_entry);
            let mut out = lines.join("\n");
            if !out.ends_with('\n') {
                out.push('\n');
            }
            return out;
        }
    }

    // Fallback: append a clean `[[mgr.prepend_keymap]]` table.
    let mut out = existing.trim_end().to_owned();
    if !out.is_empty() {
        out.push_str("\n\n");
    }
    out.push_str(&format!(
        "[[mgr.prepend_keymap]]\non   = \"{}\"\nrun  = \"{}\"\ndesc = \"{}\"\n",
        escape_toml_str(on),
        escape_toml_str(run),
        escape_toml_str(desc),
    ));
    out
}
