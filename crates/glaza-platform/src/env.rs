//! Cross-platform OS paths, temporary directories, and shell quoting/command helpers.

use crate::tools::find_tool;
use std::{
    env,
    path::{Path, PathBuf},
};

/// Returns the user's home directory path (`HOME` on Unix, `USERPROFILE` / `HOMEDRIVE+HOMEPATH` on Windows).
pub fn user_home_dir() -> Option<PathBuf> {
    if let Some(h) = env::var_os("HOME").filter(|v| !v.is_empty()) {
        return Some(PathBuf::from(h));
    }
    #[cfg(windows)]
    {
        if let Some(p) = env::var_os("USERPROFILE").filter(|v| !v.is_empty()) {
            return Some(PathBuf::from(p));
        }
        if let (Some(drive), Some(path)) = (env::var_os("HOMEDRIVE"), env::var_os("HOMEPATH")) {
            let mut joined = drive;
            joined.push(path);
            if !joined.is_empty() {
                return Some(PathBuf::from(joined));
            }
        }
    }
    None
}

/// Returns `XDG_DATA_HOME` or `~/.local/share` on Unix.
pub fn xdg_data_home_dir() -> Option<PathBuf> {
    if let Some(xdg) = env::var_os("XDG_DATA_HOME").filter(|v| !v.is_empty()) {
        return Some(PathBuf::from(xdg));
    }
    user_home_dir().map(|h| h.join(".local").join("share"))
}

/// Returns the base configuration directory (`XDG_CONFIG_HOME`, `~/.config`, or `%APPDATA%` on Windows).
pub fn user_config_base_dir() -> Option<PathBuf> {
    if let Some(xdg) = env::var_os("XDG_CONFIG_HOME").filter(|v| !v.is_empty()) {
        return Some(PathBuf::from(xdg));
    }
    #[cfg(windows)]
    if let Some(appdata) = env::var_os("APPDATA").filter(|v| !v.is_empty()) {
        return Some(PathBuf::from(appdata));
    }
    user_home_dir().map(|h| h.join(".config"))
}

/// Resolves Glaza's configuration directory (`GLAZA_CONFIG_HOME`, `XDG_CONFIG_HOME`, `%APPDATA%`, or `~/.config/glaza`).
pub fn glaza_config_dir() -> Option<PathBuf> {
    if let Some(p) = env::var_os("GLAZA_CONFIG_HOME").filter(|v| !v.is_empty()) {
        return Some(PathBuf::from(p));
    }
    user_config_base_dir().map(|base| base.join("glaza"))
}

/// Resolves Yazi's configuration directory (`YAZI_CONFIG_HOME`, `XDG_CONFIG_HOME`, `%APPDATA%\yazi\config`, or `~/.config/yazi`).
pub fn yazi_config_dir() -> Option<PathBuf> {
    if let Some(p) = env::var_os("YAZI_CONFIG_HOME").filter(|v| !v.is_empty()) {
        return Some(PathBuf::from(p));
    }
    if let Some(xdg) = env::var_os("XDG_CONFIG_HOME").filter(|v| !v.is_empty()) {
        return Some(PathBuf::from(xdg).join("yazi"));
    }
    #[cfg(windows)]
    if let Some(appdata) = env::var_os("APPDATA").filter(|v| !v.is_empty()) {
        return Some(PathBuf::from(appdata).join("yazi").join("config"));
    }
    user_home_dir().map(|h| h.join(".config").join("yazi"))
}

/// Creates the per-session temporary root for Yazi config/DDS sockets.
///
/// On Unix, prefers `/tmp` to stay under macOS `sun_path` socket length limits;
/// on Windows, uses `std::env::temp_dir()`.
pub fn yazi_socket_temp_root() -> std::io::Result<tempfile::TempDir> {
    #[cfg(unix)]
    {
        tempfile::Builder::new().prefix("glaza-").tempdir_in("/tmp")
    }
    #[cfg(not(unix))]
    {
        tempfile::Builder::new().prefix("glaza-").tempdir()
    }
}

/// Returns the default filesystem root path for the current OS (`"/"` on Unix, `SystemDrive` on Windows).
pub fn default_root_dir() -> String {
    #[cfg(windows)]
    {
        if let Some(drive) = env::var("SystemDrive")
            .ok()
            .filter(|s| !s.trim().is_empty())
        {
            let clean = drive.trim().trim_end_matches('\\');
            return format!("{clean}\\");
        }
        "C:\\".to_owned()
    }
    #[cfg(not(windows))]
    {
        "/".to_owned()
    }
}

/// Expands leading `~`, `~/`, or `~\` against a provided `home` directory override.
pub fn expand_home_path_with_base(raw: &str, home: Option<&Path>) -> PathBuf {
    if raw == "~"
        && let Some(home) = home
    {
        return home.to_path_buf();
    }
    if let Some(rest) = raw.strip_prefix("~/").or_else(|| raw.strip_prefix("~\\"))
        && let Some(home) = home
    {
        return home.join(rest);
    }
    PathBuf::from(raw)
}

/// Expands leading `~`, `~/`, or `~\` against [`user_home_dir`].
pub fn expand_home_path(raw: &str) -> PathBuf {
    let home = user_home_dir();
    expand_home_path_with_base(raw, home.as_deref())
}

/// Quotes a command argument safely for the host platform shell.
pub fn shell_quote(s: &str) -> String {
    shell_quote_for_platform(s, cfg!(windows))
}

pub(crate) fn shell_quote_for_platform(s: &str, is_windows: bool) -> String {
    if is_windows {
        format!("\"{}\"", s.replace('"', "\\\""))
    } else {
        format!("'{}'", s.replace('\'', "'\"'\"'"))
    }
}

/// Builds an async shell command running `cmd` in `cwd` using the host platform shell.
pub fn build_shell_command(cmd: &str, cwd: &Path) -> tokio::process::Command {
    #[cfg(windows)]
    {
        let mut c = if let Some(pwsh) = find_tool("pwsh").or_else(|| find_tool("powershell")) {
            let mut p = tokio::process::Command::new(pwsh);
            p.args(["-NoProfile", "-Command", cmd]);
            p
        } else {
            let comspec = env::var_os("ComSpec")
                .filter(|v| !v.is_empty())
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from("cmd.exe"));
            let mut p = tokio::process::Command::new(comspec);
            p.args(["/C", cmd]);
            p
        };
        c.current_dir(cwd);
        c
    }
    #[cfg(not(windows))]
    {
        let sh = find_tool("sh").unwrap_or_else(|| PathBuf::from("sh"));
        let mut c = tokio::process::Command::new(sh);
        c.arg("-c").arg(cmd).current_dir(cwd);
        c
    }
}

#[cfg(test)]
mod tests {
    use super::shell_quote_for_platform;

    #[test]
    fn quotes_arguments_for_posix_and_windows() {
        assert_eq!(
            shell_quote_for_platform("/tmp/a 'b'.txt", false),
            "'/tmp/a '\"'\"'b'\"'\"'.txt'"
        );
        assert_eq!(
            shell_quote_for_platform(r#"C:\My Files\doc "1".txt"#, true),
            r#""C:\My Files\doc \"1\".txt""#
        );
    }
}
