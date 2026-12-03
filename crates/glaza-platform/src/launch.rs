//! OS launch, reveal-in-Finder, and external terminal helpers.

use anyhow::{Result, ensure};
use std::path::Path;

/// Opens `path_str` with the platform's default application (`open` / `xdg-open`).
pub fn open_with_default(path_str: &str) -> Result<()> {
    let path = Path::new(path_str);
    ensure!(path.is_absolute() && path.exists(), "Path does not exist: {path_str}");
    let status = if cfg!(target_os = "macos") {
        std::process::Command::new("open").arg(path).status()?
    } else {
        std::process::Command::new("xdg-open").arg(path).status()?
    };
    ensure!(status.success(), "Could not open {}", path.display());
    Ok(())
}

/// Reveals `path_str` in Finder (macOS) or opens its parent directory (`xdg-open`).
pub fn reveal_in_finder(path_str: &str) -> Result<()> {
    let path = Path::new(path_str);
    ensure!(path.is_absolute() && path.exists(), "Path does not exist: {path_str}");
    let status = if cfg!(target_os = "macos") {
        std::process::Command::new("open").arg("-R").arg(path).status()?
    } else {
        let dir = path.parent().unwrap_or(path);
        std::process::Command::new("xdg-open").arg(dir).status()?
    };
    ensure!(status.success(), "Could not reveal {}", path.display());
    Ok(())
}

/// Opens `path_str` with the specified application bundle or executable `app_path`.
pub fn open_with_application(path_str: &str, app_path: &Path) -> Result<()> {
    let path = Path::new(path_str);
    ensure!(path.is_absolute() && path.exists(), "Path does not exist: {path_str}");
    let status = if cfg!(target_os = "macos") {
        std::process::Command::new("open")
            .arg("-a")
            .arg(app_path)
            .arg(path)
            .status()?
    } else {
        std::process::Command::new(app_path).arg(path).status()?
    };
    ensure!(status.success(), "Could not open {} with {}", path.display(), app_path.display());
    Ok(())
}

/// Runs `cmd` inside `cwd` in an external macOS Terminal window via AppleScript.
#[cfg(target_os = "macos")]
pub fn open_shell_in_terminal(cmd: &str, cwd: &Path) -> Result<()> {
    let cd_part = format!("cd '{}' && {cmd}", cwd.display().to_string().replace('\'', "'\"'\"'"));
    let escaped = cd_part.replace('\\', "\\\\").replace('"', "\\\"");
    let script = format!("tell application \"Terminal\"\nactivate\ndo script \"{escaped}\"\nend tell");
    let status = std::process::Command::new("osascript")
        .arg("-e")
        .arg(&script)
        .status()?;
    ensure!(status.success(), "Could not launch Terminal.app");
    Ok(())
}

/// Returns an error on non-macOS platforms where external Terminal launch is unimplemented.
#[cfg(not(target_os = "macos"))]
pub fn open_shell_in_terminal(_cmd: &str, _cwd: &Path) -> Result<()> {
    anyhow::bail!("Opening external Terminal is only implemented on macOS")
}
