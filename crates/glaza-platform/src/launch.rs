//! Cross-platform OS file launching, file-manager reveal, `.desktop` Exec handling, and external terminals.

use anyhow::{Result, ensure};
use std::path::Path;
#[cfg(any(not(target_os = "macos"), test))]
use std::path::PathBuf;

macro_rules! define_terminal_specs {
    (
        $spec_const:ident,
        $spec_cfg:meta,
        $known_doc:literal,
        $known_cfg:meta,
        prefix [$($prefix:literal),*],
        entries [$(($label:literal, $bin:literal, $auto:expr)),* $(,)?]
    ) => {
        #[$spec_cfg]
        const $spec_const: &[(&str, &str, bool)] = &[$(($label, $bin, $auto)),*];

        #[doc = $known_doc]
        #[$known_cfg]
        pub const KNOWN_TERMINAL_APPS: &[&str] = &[$($prefix,)* $($label),*];
    };
}

/// Common terminal emulators shown as quick presets in Settings for the active OS.
#[cfg(target_os = "macos")]
pub const KNOWN_TERMINAL_APPS: &[&str] = &[
    "Terminal.app",
    "iTerm",
    "Ghostty",
    "WezTerm",
    "Alacritty",
    "kitty",
    "Warp",
];

define_terminal_specs!(
    LINUX_TERMINAL_SPECS,
    cfg(any(all(unix, not(target_os = "macos")), test)),
    "Common terminal emulators shown as quick presets in Settings for Linux.",
    cfg(all(unix, not(target_os = "macos"))),
    prefix ["System Default"],
    entries [
        ("WezTerm", "wezterm", true),
        ("Alacritty", "alacritty", true),
        ("kitty", "kitty", true),
        ("Ghostty", "ghostty", true),
        ("GNOME Terminal", "gnome-terminal", true),
        ("Konsole", "konsole", true),
        ("xfce4-terminal", "xfce4-terminal", true),
        ("foot", "foot", true),
        ("Tilix", "tilix", true),
        ("xterm", "xterm", true),
    ]
);

define_terminal_specs!(
    WINDOWS_TERMINAL_SPECS,
    cfg(any(windows, test)),
    "Common terminal emulators shown as quick presets in Settings for Windows.",
    cfg(windows),
    prefix [],
    entries [
        ("Windows Terminal", "wt", true),
        ("PowerShell 7", "pwsh", true),
        ("PowerShell", "powershell", true),
        ("WezTerm", "wezterm", false),
        ("Alacritty", "alacritty", false),
        ("cmd.exe", "cmd", true),
    ]
);

/// Returns the default terminal preset label for the active OS.
pub fn default_terminal_app() -> &'static str {
    #[cfg(target_os = "macos")]
    {
        "Terminal.app"
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        "System Default"
    }
    #[cfg(windows)]
    {
        "Windows Terminal"
    }
}

/// Encodes an absolute filesystem path as a `file://` URI for D-Bus FileManager1.
#[cfg(any(all(unix, not(target_os = "macos")), test))]
pub(crate) fn file_url_for_path(path: &Path) -> String {
    let raw = path.to_string_lossy();
    let mut out = String::from("file://");
    for b in raw.as_bytes() {
        let keep = b.is_ascii_alphanumeric() || matches!(b, b'/' | b'-' | b'_' | b'.' | b'~');
        if keep {
            out.push(*b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// Splits an XDG `.desktop` `Exec=` template and substitutes `%f`/`%F`/`%u`/`%U` with `target_path`.
#[cfg(any(all(unix, not(target_os = "macos")), test))]
pub(crate) fn parse_desktop_exec_args(exec_line: &str, target_path: &str) -> Option<(String, Vec<String>)> {
    let mut tokens = Vec::new();
    let mut cur = String::new();
    let mut quote: Option<char> = None;
    let mut chars = exec_line.trim().chars().peekable();

    while let Some(ch) = chars.next() {
        match quote {
            Some(q) if ch == q => quote = None,
            Some('"') if ch == '\\' => {
                if let Some(next) = chars.next() {
                    cur.push(next);
                }
            }
            Some(_) => cur.push(ch),
            None if ch == '"' || ch == '\'' => quote = Some(ch),
            None if ch == '\\' => {
                if let Some(next) = chars.next() {
                    cur.push(next);
                }
            }
            None if ch.is_whitespace() => {
                if !cur.is_empty() {
                    tokens.push(std::mem::take(&mut cur));
                }
            }
            None => cur.push(ch),
        }
    }
    if !cur.is_empty() {
        tokens.push(cur);
    }

    let mut iter = tokens.into_iter();
    let bin = iter.next()?;
    let mut args = Vec::new();
    let mut inserted_target = false;

    for tok in iter {
        match tok.as_str() {
            "%f" | "%F" | "%u" | "%U" => {
                args.push(target_path.to_owned());
                inserted_target = true;
            }
            "%i" | "%c" | "%k" | "%d" | "%D" | "%n" | "%N" | "%v" | "%m" => {}
            _ if tok.contains("%f") || tok.contains("%u") => {
                let replaced = tok.replace("%f", target_path).replace("%u", target_path);
                args.push(replaced);
                inserted_target = true;
            }
            _ => args.push(tok),
        }
    }
    if !inserted_target {
        args.push(target_path.to_owned());
    }
    Some((bin, args))
}

/// Opens `path_str` with the platform's default application (`open` / `xdg-open` / `ShellExecuteW`).
pub fn open_with_default(path_str: &str) -> Result<()> {
    let path = Path::new(path_str);
    ensure!(path.is_absolute() && path.exists(), "Path does not exist: {path_str}");

    #[cfg(target_os = "macos")]
    {
        let status = std::process::Command::new("open").arg(path).status()?;
        ensure!(status.success(), "Could not open {}", path.display());
        Ok(())
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let xdg = crate::tools::find_tool("xdg-open").unwrap_or_else(|| PathBuf::from("xdg-open"));
        let status = std::process::Command::new(xdg).arg(path).status()?;
        ensure!(status.success(), "Could not open {}", path.display());
        Ok(())
    }

    #[cfg(windows)]
    {
        win_shell_execute_open(path)
    }
}

/// Reveals `path_str` in Finder (macOS), D-Bus FileManager1 / `xdg-open` (Linux), or Explorer (Windows).
pub fn reveal_in_finder(path_str: &str) -> Result<()> {
    let path = Path::new(path_str);
    ensure!(path.is_absolute() && path.exists(), "Path does not exist: {path_str}");

    #[cfg(target_os = "macos")]
    {
        let status = std::process::Command::new("open").arg("-R").arg(path).status()?;
        ensure!(status.success(), "Could not reveal {}", path.display());
        Ok(())
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    {
        if let Some(gdbus) = crate::tools::find_tool("gdbus") {
            let uri = file_url_for_path(path);
            let array_arg = format!("['{}']", uri.replace('\'', "\\'"));
            let ok = std::process::Command::new(gdbus)
                .args([
                    "call",
                    "--session",
                    "--dest",
                    "org.freedesktop.FileManager1",
                    "--object-path",
                    "/org/freedesktop/FileManager1",
                    "--method",
                    "org.freedesktop.FileManager1.ShowItems",
                    &array_arg,
                    "",
                ])
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .status()
                .is_ok_and(|s| s.success());
            if ok {
                return Ok(());
            }
        }
        let dir = path.parent().unwrap_or(path);
        let xdg = crate::tools::find_tool("xdg-open").unwrap_or_else(|| PathBuf::from("xdg-open"));
        let status = std::process::Command::new(xdg).arg(dir).status()?;
        ensure!(status.success(), "Could not reveal {}", path.display());
        Ok(())
    }

    #[cfg(windows)]
    {
        use anyhow::Context;
        let explorer =
            crate::tools::find_tool("explorer").unwrap_or_else(|| PathBuf::from("explorer.exe"));
        let mut arg = std::ffi::OsString::from("/select,");
        arg.push(path.as_os_str());
        std::process::Command::new(explorer)
            .arg(arg)
            .spawn()
            .with_context(|| format!("Could not reveal {}", path.display()))?;
        Ok(())
    }
}

/// Opens `path_str` with the specified application bundle, `.desktop` file, or executable `app_path`.
pub fn open_with_application(path_str: &str, app_path: &Path) -> Result<()> {
    let path = Path::new(path_str);
    ensure!(path.is_absolute() && path.exists(), "Path does not exist: {path_str}");

    #[cfg(target_os = "macos")]
    {
        let status = std::process::Command::new("open")
            .arg("-a")
            .arg(app_path)
            .arg(path)
            .status()?;
        ensure!(status.success(), "Could not open {} with {}", path.display(), app_path.display());
        Ok(())
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    {
        use anyhow::Context;
        if app_path.extension().and_then(|e| e.to_str()) == Some("desktop")
            && let Ok(raw) = std::fs::read_to_string(app_path)
            && let Some(entry) = crate::apps::parse_desktop_entry(&raw)
            && let Some((bin, args)) = parse_desktop_exec_args(&entry.exec, path_str)
        {
            let resolved = crate::tools::find_tool(&bin).unwrap_or_else(|| PathBuf::from(&bin));
            std::process::Command::new(resolved)
                .args(args)
                .stdin(std::process::Stdio::null())
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .spawn()
                .with_context(|| {
                    format!("Could not open {} with {}", path.display(), app_path.display())
                })?;
            return Ok(());
        }
        std::process::Command::new(app_path)
            .arg(path)
            .spawn()
            .with_context(|| {
                format!("Could not open {} with {}", path.display(), app_path.display())
            })?;
        Ok(())
    }

    #[cfg(windows)]
    {
        use anyhow::Context;
        std::process::Command::new(app_path)
            .arg(path)
            .spawn()
            .with_context(|| {
                format!("Could not open {} with {}", path.display(), app_path.display())
            })?;
        Ok(())
    }
}

#[cfg(windows)]
fn win_shell_execute_open(path: &Path) -> Result<()> {
    use std::{ffi::c_void, os::windows::ffi::OsStrExt, ptr};

    #[link(name = "shell32")]
    unsafe extern "system" {
        fn ShellExecuteW(
            hwnd: *mut c_void,
            lp_operation: *const u16,
            lp_file: *const u16,
            lp_parameters: *const u16,
            lp_directory: *const u16,
            n_show_cmd: i32,
        ) -> isize;
    }

    let op: Vec<u16> = "open\0".encode_utf16().collect();
    let file: Vec<u16> = path
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let code = unsafe {
        ShellExecuteW(
            ptr::null_mut(),
            op.as_ptr(),
            file.as_ptr(),
            ptr::null(),
            ptr::null(),
            1, // SW_SHOWNORMAL
        )
    };
    ensure!(code > 32, "ShellExecuteW failed with code {code} for {}", path.display());
    Ok(())
}

#[cfg(any(target_os = "macos", test))]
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

#[cfg(any(target_os = "macos", test))]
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

#[cfg(any(all(unix, not(target_os = "macos")), test))]
pub(crate) fn build_linux_terminal_plan<F>(
    cmd: &str,
    cwd: &Path,
    terminal_app: Option<&str>,
    resolver: F,
) -> Option<(PathBuf, Vec<String>)>
where
    F: Fn(&str) -> Option<PathBuf>,
{
    let raw_target = terminal_app
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("System Default");
    let canonical = canonical_terminal_name(raw_target);
    let is_auto = matches!(canonical.as_str(), "system default" | "default" | "terminal");

    let candidates: Vec<&str> = if is_auto {
        LINUX_TERMINAL_SPECS
            .iter()
            .filter(|(_, bin, auto)| *auto && *bin != "xterm")
            .map(|(_, bin, _)| *bin)
            .chain(["x-terminal-emulator", "xterm"])
            .collect()
    } else {
        let matched = LINUX_TERMINAL_SPECS.iter().find_map(|(label, bin, _)| {
            (canonical == label.to_ascii_lowercase() || canonical == *bin).then_some(*bin)
        });
        vec![matched.unwrap_or(raw_target)]
    };

    let mut chosen_name = None;
    let mut chosen_bin = None;
    for cand in candidates {
        if let Some(bin) = resolver(cand) {
            chosen_name = Some(canonical_terminal_name(cand));
            chosen_bin = Some(bin);
            break;
        }
    }
    let bin = chosen_bin?;
    let kind = chosen_name.unwrap_or_default();

    let cwd_str = cwd.display().to_string();
    let shell_bin = std::env::var("SHELL")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| "/bin/sh".to_owned());
    let has_cmd = !cmd.trim().is_empty();
    let wrapped_cmd = format!("{cmd}; exec {shell_bin} -i");

    let mut args = Vec::new();
    match kind.as_str() {
        "wezterm" => {
            args.extend(["start".to_owned(), "--cwd".to_owned(), cwd_str]);
            if has_cmd {
                args.extend(["--".to_owned(), shell_bin, "-ic".to_owned(), wrapped_cmd]);
            }
        }
        "alacritty" => {
            args.extend(["--working-directory".to_owned(), cwd_str]);
            if has_cmd {
                args.extend(["-e".to_owned(), shell_bin, "-ic".to_owned(), wrapped_cmd]);
            }
        }
        "kitty" => {
            args.extend(["--directory".to_owned(), cwd_str]);
            if has_cmd {
                args.extend([shell_bin, "-ic".to_owned(), wrapped_cmd]);
            }
        }
        "ghostty" | "foot" | "tilix" => {
            args.push(format!("--working-directory={cwd_str}"));
            if has_cmd {
                args.extend(["-e".to_owned(), shell_bin, "-ic".to_owned(), wrapped_cmd]);
            }
        }
        "gnome-terminal" => {
            args.push(format!("--working-directory={cwd_str}"));
            if has_cmd {
                args.extend(["--".to_owned(), shell_bin, "-ic".to_owned(), wrapped_cmd]);
            }
        }
        "konsole" => {
            args.extend(["--workdir".to_owned(), cwd_str]);
            if has_cmd {
                args.extend(["-e".to_owned(), shell_bin, "-ic".to_owned(), wrapped_cmd]);
            }
        }
        "xfce4-terminal" => {
            args.push(format!("--working-directory={cwd_str}"));
            if has_cmd {
                let cmdline = format!("{} -ic {}", shell_quote_single(&shell_bin), shell_quote_single(&wrapped_cmd));
                args.extend(["-e".to_owned(), cmdline]);
            }
        }
        _ => {
            if has_cmd {
                let cd_cmd = format!("cd {} && {wrapped_cmd}", shell_quote_single(&cwd_str));
                args.extend(["-e".to_owned(), shell_bin, "-ic".to_owned(), cd_cmd]);
            }
        }
    }

    Some((bin, args))
}

#[cfg(any(windows, test))]
pub(crate) fn build_windows_terminal_plan<F>(
    cmd: &str,
    cwd: &Path,
    terminal_app: Option<&str>,
    resolver: F,
) -> Option<(PathBuf, Vec<String>)>
where
    F: Fn(&str) -> Option<PathBuf>,
{
    let raw_target = terminal_app
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("Windows Terminal");
    let canonical = canonical_terminal_name(raw_target);
    let is_auto = matches!(canonical.as_str(), "windows terminal" | "wt" | "terminal");

    let candidates: Vec<(&str, &str)> = if is_auto {
        WINDOWS_TERMINAL_SPECS
            .iter()
            .filter(|(_, _, auto)| *auto)
            .map(|(_, bin, _)| (*bin, *bin))
            .collect()
    } else {
        let matched = WINDOWS_TERMINAL_SPECS.iter().find_map(|(label, bin, _)| {
            (canonical == label.to_ascii_lowercase() || canonical == *bin).then_some((*bin, *bin))
        });
        vec![matched.unwrap_or((raw_target, canonical.as_str()))]
    };

    let mut resolved: Option<(PathBuf, String)> = None;
    for (bin_name, kind_key) in candidates {
        if let Some(bin) = resolver(bin_name) {
            resolved = Some((bin, kind_key.to_owned()));
            break;
        }
    }
    let (bin, kind) = resolved?;

    let cwd_str = cwd.display().to_string();
    let has_cmd = !cmd.trim().is_empty();
    let mut args = Vec::new();
    match kind.as_str() {
        "wt" => {
            args.extend(["-d".to_owned(), cwd_str]);
            if has_cmd {
                let shell = if resolver("pwsh").is_some() {
                    "pwsh"
                } else {
                    "powershell"
                };
                args.extend([shell.to_owned(), "-NoExit".to_owned(), "-Command".to_owned(), cmd.to_owned()]);
            }
        }
        "wezterm" => {
            args.extend(["start".to_owned(), "--cwd".to_owned(), cwd_str]);
            if has_cmd {
                args.extend(["--".to_owned(), "cmd".to_owned(), "/K".to_owned(), cmd.to_owned()]);
            }
        }
        "alacritty" => {
            args.extend(["--working-directory".to_owned(), cwd_str]);
            if has_cmd {
                args.extend(["-e".to_owned(), "cmd".to_owned(), "/K".to_owned(), cmd.to_owned()]);
            }
        }
        "pwsh" | "powershell" => {
            let escaped = cwd_str.replace('\'', "''");
            let script = if has_cmd {
                format!("Set-Location -LiteralPath '{escaped}'; {cmd}")
            } else {
                format!("Set-Location -LiteralPath '{escaped}'")
            };
            args.extend(["-NoExit".to_owned(), "-Command".to_owned(), script]);
        }
        _ => {
            let body = if has_cmd {
                format!("cd /d \"{cwd_str}\" && {cmd}")
            } else {
                format!("cd /d \"{cwd_str}\"")
            };
            args.extend(["/K".to_owned(), body]);
        }
    }

    Some((bin, args))
}

/// Runs `cmd` inside `cwd` using the configured platform terminal application.
pub fn open_shell_in_terminal(
    cmd: &str,
    cwd: &Path,
    terminal_app: Option<&str>,
) -> Result<()> {
    #[cfg(target_os = "macos")]
    {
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

    #[cfg(all(unix, not(target_os = "macos")))]
    {
        use anyhow::Context;
        let (bin, args) =
            build_linux_terminal_plan(cmd, cwd, terminal_app, crate::tools::find_tool)
                .with_context(|| {
                    format!(
                        "No supported terminal emulator found for '{}'",
                        terminal_app.unwrap_or("System Default")
                    )
                })?;
        std::process::Command::new(&bin)
            .args(args)
            .current_dir(cwd)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .with_context(|| format!("Could not launch {}", bin.display()))?;
        Ok(())
    }

    #[cfg(windows)]
    {
        use anyhow::Context;
        let (bin, args) =
            build_windows_terminal_plan(cmd, cwd, terminal_app, crate::tools::find_tool)
            .with_context(|| {
                format!(
                    "No supported terminal emulator found for '{}'",
                    terminal_app.unwrap_or("Windows Terminal")
                )
            })?;
        std::process::Command::new(&bin)
            .args(args)
            .current_dir(cwd)
            .spawn()
            .with_context(|| format!("Could not launch {}", bin.display()))?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::{
        TerminalLaunchMode, build_linux_terminal_plan, build_terminal_launch_mode,
        build_windows_terminal_plan, file_url_for_path, parse_desktop_exec_args,
    };
    use std::path::{Path, PathBuf};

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

    #[test]
    fn builds_linux_and_windows_terminal_plans_and_desktop_helpers() {
        let cwd = Path::new("/tmp/my work");
        let (linux_bin, linux_args) = build_linux_terminal_plan("htop", cwd, None, |name| {
            (name == "kitty").then(|| PathBuf::from("/usr/bin/kitty"))
        })
        .unwrap();
        assert_eq!(linux_bin, Path::new("/usr/bin/kitty"));
        assert_eq!(&linux_args[..2], ["--directory", "/tmp/my work"]);
        assert!(linux_args.iter().any(|a| a.contains("htop")));

        let (wt_bin, wt_args) = build_windows_terminal_plan("git status", cwd, None, |name| match name
        {
            "wt" => Some(PathBuf::from("wt.exe")),
            "pwsh" => Some(PathBuf::from("pwsh.exe")),
            _ => None,
        })
        .unwrap();
        assert_eq!(wt_bin, Path::new("wt.exe"));
        assert_eq!(
            wt_args,
            vec!["-d", "/tmp/my work", "pwsh", "-NoExit", "-Command", "git status"]
        );

        let (bin, args) =
            parse_desktop_exec_args("\"/usr/bin/code\" --reuse-window %F", "/tmp/a b.rs").unwrap();
        assert_eq!(bin, "/usr/bin/code");
        assert_eq!(args, vec!["--reuse-window", "/tmp/a b.rs"]);

        assert_eq!(
            file_url_for_path(Path::new("/tmp/hello world.txt")),
            "file:///tmp/hello%20world.txt"
        );
    }
}
