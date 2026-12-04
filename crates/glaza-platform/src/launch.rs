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

/// Common terminal emulators shown as quick presets in Settings.
pub const KNOWN_TERMINAL_APPS: &[&str] = &[
    "Terminal.app",
    "iTerm",
    "Ghostty",
    "WezTerm",
    "Alacritty",
    "kitty",
    "Warp",
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum TerminalLaunchMode {
    AppleScript {
        script: String,
    },
    Command {
        program: String,
        args: Vec<String>,
    },
    CommandScript {
        app_target: String,
        script_body: String,
    },
}

fn shell_quote_single(s: &str) -> String {
    format!("'{}'", s.replace('\'', "'\"'\"'"))
}

fn canonical_terminal_name(raw: &str) -> String {
    let trimmed = raw.trim();
    let stem = Path::new(trimmed)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or(trimmed);
    stem.to_ascii_lowercase()
}

pub(crate) fn build_terminal_launch_mode(
    cmd: &str,
    cwd: &Path,
    terminal_app: Option<&str>,
) -> TerminalLaunchMode {
    let target = terminal_app
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("Terminal.app");
    let kind = canonical_terminal_name(target);
    let cwd_str = cwd.display().to_string();
    let shell_bin = std::env::var("SHELL")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| "/bin/zsh".to_owned());
    let has_cmd = !cmd.trim().is_empty();
    let cd_cmd = if has_cmd {
        format!("cd {} && {cmd}", shell_quote_single(&cwd_str))
    } else {
        format!("cd {}", shell_quote_single(&cwd_str))
    };

    match kind.as_str() {
        "terminal" => {
            let escaped = cd_cmd.replace('\\', "\\\\").replace('"', "\\\"");
            TerminalLaunchMode::AppleScript {
                script: format!(
                    "tell application \"Terminal\"\nactivate\ndo script \"{escaped}\"\nend tell"
                ),
            }
        }
        "iterm" | "iterm2" => {
            let escaped = cd_cmd.replace('\\', "\\\\").replace('"', "\\\"");
            TerminalLaunchMode::AppleScript {
                script: format!(
                    "tell application \"iTerm\"\nactivate\nset newWin to (create window with default profile)\ntell current session of newWin\nwrite text \"{escaped}\"\nend tell\nend tell"
                ),
            }
        }
        "ghostty" => {
            let mut args = vec![
                "-na".to_owned(),
                target.to_owned(),
                "--args".to_owned(),
                format!("--working-directory={cwd_str}"),
            ];
            if has_cmd {
                args.push("-e".to_owned());
                args.push(shell_bin.clone());
                args.push("-ic".to_owned());
                args.push(format!("{cmd}; exec {shell_bin} -l"));
            }
            TerminalLaunchMode::Command {
                program: "open".to_owned(),
                args,
            }
        }
        "wezterm" => {
            let mut args = vec![
                "-na".to_owned(),
                target.to_owned(),
                "--args".to_owned(),
                "start".to_owned(),
                "--cwd".to_owned(),
                cwd_str,
            ];
            if has_cmd {
                args.push("--".to_owned());
                args.push(shell_bin.clone());
                args.push("-ic".to_owned());
                args.push(format!("{cmd}; exec {shell_bin} -l"));
            }
            TerminalLaunchMode::Command {
                program: "open".to_owned(),
                args,
            }
        }
        "alacritty" => {
            let mut args = vec![
                "-na".to_owned(),
                target.to_owned(),
                "--args".to_owned(),
                "--working-directory".to_owned(),
                cwd_str,
            ];
            if has_cmd {
                args.push("-e".to_owned());
                args.push(shell_bin.clone());
                args.push("-ic".to_owned());
                args.push(format!("{cmd}; exec {shell_bin} -l"));
            }
            TerminalLaunchMode::Command {
                program: "open".to_owned(),
                args,
            }
        }
        "kitty" => {
            let mut args = vec![
                "-na".to_owned(),
                target.to_owned(),
                "--args".to_owned(),
                "--directory".to_owned(),
                cwd_str,
            ];
            if has_cmd {
                args.push(shell_bin.clone());
                args.push("-ic".to_owned());
                args.push(format!("{cmd}; exec {shell_bin} -l"));
            }
            TerminalLaunchMode::Command {
                program: "open".to_owned(),
                args,
            }
        }
        _ => {
            if !has_cmd {
                TerminalLaunchMode::Command {
                    program: "open".to_owned(),
                    args: vec!["-a".to_owned(), target.to_owned(), cwd_str],
                }
            } else {
                let script_body = format!(
                    "#!/bin/sh\nrm -f \"$0\"\ncd {} || exit 1\n{cmd}\nexec {} -l\n",
                    shell_quote_single(&cwd_str),
                    shell_quote_single(&shell_bin)
                );
                TerminalLaunchMode::CommandScript {
                    app_target: target.to_owned(),
                    script_body,
                }
            }
        }
    }
}

/// Runs `cmd` inside `cwd` using the configured macOS terminal application (`Terminal.app` by default).
#[cfg(target_os = "macos")]
pub fn open_shell_in_terminal(
    cmd: &str,
    cwd: &Path,
    terminal_app: Option<&str>,
) -> Result<()> {
    match build_terminal_launch_mode(cmd, cwd, terminal_app) {
        TerminalLaunchMode::AppleScript { script } => {
            let status = std::process::Command::new("osascript")
                .arg("-e")
                .arg(&script)
                .status()?;
            ensure!(
                status.success(),
                "Could not launch {}",
                terminal_app.unwrap_or("Terminal.app")
            );
        }
        TerminalLaunchMode::Command { program, args } => {
            let status = std::process::Command::new(&program).args(&args).status()?;
            ensure!(
                status.success(),
                "Could not launch {}",
                terminal_app.unwrap_or("Terminal.app")
            );
        }
        TerminalLaunchMode::CommandScript {
            app_target,
            script_body,
        } => {
            use std::os::unix::fs::PermissionsExt;
            let nonce = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |d| d.as_nanos());
            let script_path = std::env::temp_dir().join(format!(
                "glaza-term-{}-{nonce}.command",
                std::process::id()
            ));
            std::fs::write(&script_path, script_body)?;
            std::fs::set_permissions(&script_path, std::fs::Permissions::from_mode(0o700))?;
            let status = std::process::Command::new("open")
                .arg("-a")
                .arg(&app_target)
                .arg(&script_path)
                .status()?;
            if !status.success() {
                let _ = std::fs::remove_file(&script_path);
                anyhow::bail!("Could not launch {app_target}");
            }
        }
    }
    Ok(())
}

/// Returns an error on non-macOS platforms where external Terminal launch is unimplemented.
#[cfg(not(target_os = "macos"))]
pub fn open_shell_in_terminal(
    _cmd: &str,
    _cwd: &Path,
    _terminal_app: Option<&str>,
) -> Result<()> {
    anyhow::bail!("Opening external terminal is only implemented on macOS")
}

#[cfg(test)]
mod tests {
    use super::{TerminalLaunchMode, build_terminal_launch_mode};
    use std::path::Path;

    #[test]
    fn builds_launch_plans_for_default_and_custom_terminals() {
        let cwd = Path::new("/tmp/work dir");
        match build_terminal_launch_mode("ls -la", cwd, None) {
            TerminalLaunchMode::AppleScript { script } => {
                assert!(script.contains("tell application \"Terminal\""));
                assert!(script.contains("/tmp/work dir"));
                assert!(script.contains("ls -la"));
            }
            other => panic!("unexpected default plan: {other:?}"),
        }
        match build_terminal_launch_mode("git status", cwd, Some("iTerm2")) {
            TerminalLaunchMode::AppleScript { script } => {
                assert!(script.contains("tell application \"iTerm\""));
                assert!(script.contains("git status"));
            }
            other => panic!("unexpected iterm plan: {other:?}"),
        }
        match build_terminal_launch_mode("hx .", cwd, Some("Ghostty")) {
            TerminalLaunchMode::Command { program, args } => {
                assert_eq!(program, "open");
                assert!(args.iter().any(|a| a == "Ghostty"));
                assert!(args.iter().any(|a| a.starts_with("--working-directory=/tmp/work dir")));
                assert!(args.iter().any(|a| a.contains("hx .")));
            }
            other => panic!("unexpected ghostty plan: {other:?}"),
        }
        match build_terminal_launch_mode("cargo test", cwd, Some("Warp.app")) {
            TerminalLaunchMode::CommandScript {
                app_target,
                script_body,
            } => {
                assert_eq!(app_target, "Warp.app");
                assert!(script_body.contains("rm -f \"$0\""));
                assert!(script_body.contains("cargo test"));
            }
            other => panic!("unexpected generic .app plan: {other:?}"),
        }
    }
}
