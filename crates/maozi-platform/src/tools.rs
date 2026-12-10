//! Unified cross-platform CLI tool discovery and configuration override registry.

use std::{
    collections::BTreeMap,
    env,
    ffi::OsString,
    path::{Path, PathBuf},
    sync::{OnceLock, RwLock},
};

static TOOL_OVERRIDES: OnceLock<RwLock<BTreeMap<String, PathBuf>>> = OnceLock::new();

fn overrides_lock() -> &'static RwLock<BTreeMap<String, PathBuf>> {
    TOOL_OVERRIDES.get_or_init(|| RwLock::new(BTreeMap::new()))
}

fn normalize_tool_key(name: &str) -> String {
    let trimmed = name.trim();
    let stem = trimmed
        .strip_suffix(".exe")
        .or_else(|| trimmed.strip_suffix(".EXE"))
        .unwrap_or(trimmed);
    stem.to_ascii_lowercase()
}

/// Installs global `[tools]` path overrides (typically loaded from Maozi's `config.toml`).
pub fn set_tool_overrides<I, K, P>(entries: I)
where
    I: IntoIterator<Item = (K, P)>,
    K: AsRef<str>,
    P: AsRef<Path>,
{
    let mut map = BTreeMap::new();
    for (k, p) in entries {
        let key = normalize_tool_key(k.as_ref());
        let path = p.as_ref();
        if !key.is_empty() && !path.as_os_str().is_empty() {
            map.insert(key, path.to_path_buf());
        }
    }
    if let Ok(mut guard) = overrides_lock().write() {
        *guard = map;
    }
}

fn env_override_for(name: &str) -> Option<PathBuf> {
    let key_suffix: String = normalize_tool_key(name)
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_uppercase()
            } else {
                '_'
            }
        })
        .collect();
    let var = format!("MAOZI_TOOL_{key_suffix}");
    env::var_os(var)
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
}

fn default_pathext(is_windows: bool) -> Vec<String> {
    if !is_windows {
        return Vec::new();
    }
    if let Some(raw) = env::var_os("PATHEXT") {
        let list: Vec<String> = raw
            .to_string_lossy()
            .split(';')
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
            .collect();
        if !list.is_empty() {
            return list;
        }
    }
    vec![".EXE".into(), ".CMD".into(), ".BAT".into(), ".COM".into()]
}

fn candidate_filenames(name: &str, pathext: &[String], is_windows: bool) -> Vec<OsString> {
    let mut out = vec![OsString::from(name)];
    if is_windows && Path::new(name).extension().is_none() {
        for ext in pathext {
            let suffix = if ext.starts_with('.') {
                ext.clone()
            } else {
                format!(".{ext}")
            };
            let lower = suffix.to_ascii_lowercase();
            if lower != suffix {
                out.push(OsString::from(format!("{name}{lower}")));
            }
            out.push(OsString::from(format!("{name}{suffix}")));
        }
    }
    out
}

fn platform_search_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Some(path) = env::var_os("PATH") {
        dirs.extend(env::split_paths(&path).filter(|d| !d.as_os_str().is_empty()));
    }

    #[cfg(target_os = "macos")]
    {
        dirs.push(PathBuf::from("/opt/homebrew/bin"));
        dirs.push(PathBuf::from("/usr/local/bin"));
        dirs.push(PathBuf::from("/usr/bin"));
    }

    #[cfg(target_os = "linux")]
    {
        if let Some(home) = crate::env::user_home_dir() {
            dirs.push(home.join(".local/bin"));
            dirs.push(home.join(".cargo/bin"));
        }
        dirs.push(PathBuf::from("/usr/local/bin"));
        dirs.push(PathBuf::from("/usr/bin"));
    }

    #[cfg(target_os = "windows")]
    {
        if let Some(home) = crate::env::user_home_dir() {
            dirs.push(home.join("scoop").join("shims"));
            dirs.push(home.join(".cargo").join("bin"));
        }
        if let Some(local) = env::var_os("LOCALAPPDATA") {
            dirs.push(PathBuf::from(local).join("Microsoft").join("WinGet").join("Links"));
        }
        for var in ["ProgramFiles", "ProgramFiles(x86)"] {
            if let Some(pf) = env::var_os(var) {
                let root = PathBuf::from(pf);
                dirs.push(root.join("7-Zip"));
                dirs.push(root.join("FFmpeg").join("bin"));
                dirs.push(root.join("LibreOffice").join("program"));
                dirs.push(root.join("Git").join("usr").join("bin"));
            }
        }
    }

    dirs
}

pub(crate) fn resolve_tool_in_dirs(
    name: &str,
    explicit_override: Option<&Path>,
    env_override: Option<&Path>,
    search_dirs: &[PathBuf],
    pathext: &[String],
    is_windows: bool,
) -> Option<PathBuf> {
    for ov in [env_override, explicit_override].into_iter().flatten() {
        if ov.is_file() {
            return Some(ov.to_path_buf());
        }
    }

    let direct = Path::new(name);
    if direct.components().count() > 1 && direct.is_file() {
        return Some(direct.to_path_buf());
    }

    let names = candidate_filenames(name, pathext, is_windows);
    for dir in search_dirs {
        for cand_name in &names {
            let cand = dir.join(cand_name);
            if cand.is_file() {
                return Some(cand);
            }
        }
    }
    None
}

/// Resolves an external CLI binary path (`MAOZI_TOOL_*` -> `[tools]` overrides -> `PATH` -> OS locations).
pub fn find_tool(name: &str) -> Option<PathBuf> {
    find_tool_with_overrides(name, None)
}

/// Resolves an external CLI binary path using `extra` overrides in addition to global overrides.
pub fn find_tool_with_overrides(
    name: &str,
    extra: Option<&BTreeMap<String, PathBuf>>,
) -> Option<PathBuf> {
    let key = normalize_tool_key(name);
    let extra_ov = extra.and_then(|m| m.get(&key)).cloned();
    let global_ov = overrides_lock()
        .read()
        .ok()
        .and_then(|g| g.get(&key).cloned());
    let chosen_override = extra_ov.or(global_ov);
    let env_ov = env_override_for(name);
    let dirs = platform_search_dirs();
    let is_windows = cfg!(windows);
    let pathext = default_pathext(is_windows);
    resolve_tool_in_dirs(
        name,
        chosen_override.as_deref(),
        env_ov.as_deref(),
        &dirs,
        &pathext,
        is_windows,
    )
}

#[cfg(test)]
mod tests {
    use super::resolve_tool_in_dirs;
    use std::fs;

    #[test]
    fn resolves_windows_exe_extensions_and_priority_overrides() {
        let root = tempfile::tempdir().unwrap();
        let bin_dir = root.path().join("bin");
        let ov_dir = root.path().join("override");
        fs::create_dir_all(&bin_dir).unwrap();
        fs::create_dir_all(&ov_dir).unwrap();

        let ffmpeg_exe = bin_dir.join("ffmpeg.exe");
        let custom_ffmpeg = ov_dir.join("custom-ffmpeg.exe");
        fs::write(&ffmpeg_exe, b"exe").unwrap();
        fs::write(&custom_ffmpeg, b"ov").unwrap();

        let pathext = vec![".EXE".to_owned(), ".CMD".to_owned()];
        let dirs = vec![bin_dir];

        assert_eq!(
            resolve_tool_in_dirs("ffmpeg", None, None, &dirs, &pathext, true),
            Some(ffmpeg_exe.clone())
        );
        assert_eq!(
            resolve_tool_in_dirs("ffmpeg", Some(&custom_ffmpeg), None, &dirs, &pathext, true),
            Some(custom_ffmpeg.clone())
        );
        // Env override beats config override when both exist.
        assert_eq!(
            resolve_tool_in_dirs(
                "ffmpeg",
                Some(&custom_ffmpeg),
                Some(&ffmpeg_exe),
                &dirs,
                &pathext,
                true
            ),
            Some(ffmpeg_exe)
        );
        // On non-Windows without `.exe`, bare `"ffmpeg"` is not matched to `ffmpeg.exe`.
        assert_eq!(
            resolve_tool_in_dirs("ffmpeg", None, None, &dirs, &[], false),
            None
        );
    }
}
