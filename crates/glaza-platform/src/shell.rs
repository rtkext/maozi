//! Asynchronous external shell, zoxide, and `file` inspection helpers.

use crate::{env::build_shell_command, tools::find_tool};
use anyhow::{Context, Result, ensure};
use std::{path::Path, process::Stdio, time::Duration};
use tokio::{process::Command, time};

/// Queries `zoxide query -l` and returns up to 500 non-empty directory paths.
pub async fn query_zoxide() -> Result<Vec<String>> {
    let zoxide = find_tool("zoxide").context("zoxide is not installed or not on PATH")?;
    let output = Command::new(zoxide)
        .args(["query", "-l"])
        .stdin(Stdio::null())
        .output()
        .await
        .context("zoxide is not installed or not on PATH")?;
    ensure!(
        output.status.success(),
        "zoxide query failed: {}",
        String::from_utf8_lossy(&output.stderr).trim()
    );
    Ok(String::from_utf8_lossy(&output.stdout)
        .lines()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .take(500)
        .map(str::to_owned)
        .collect())
}

/// Executes `cmd` via the host platform shell in `cwd`, returning `(exit_code, combined_output)` capped at 64 KiB.
pub async fn run_shell_command(cmd: &str, cwd: &Path) -> Result<(i32, String)> {
    let output = build_shell_command(cmd, cwd)
        .stdin(Stdio::null())
        .output()
        .await
        .with_context(|| format!("Failed to execute: {cmd}"))?;
    let code = output.status.code().unwrap_or(-1);
    let mut text = String::from_utf8_lossy(&output.stdout).into_owned();
    let stderr = String::from_utf8_lossy(&output.stderr);
    if !stderr.trim().is_empty() {
        if !text.is_empty() && !text.ends_with('\n') {
            text.push('\n');
        }
        text.push_str(&stderr);
    }
    if text.len() > 64 * 1024 {
        text.truncate(64 * 1024);
        text.push_str("\n… (truncated)");
    }
    Ok((code, text))
}

/// Runs `file <flag> -- <path>` with a 600ms timeout, falling back to magic-byte inspection when `file` is absent.
pub async fn describe_file_with_tool(path: &Path, flag: &str) -> Option<String> {
    if let Some(file_bin) = find_tool("file")
        && let Ok(Ok(out)) = time::timeout(
            Duration::from_millis(600),
            Command::new(file_bin)
                .arg(flag)
                .arg("--")
                .arg(path)
                .stdin(Stdio::null())
                .kill_on_drop(true)
                .output(),
        )
        .await
        && out.status.success()
    {
        let text = String::from_utf8_lossy(&out.stdout).trim().to_owned();
        if !text.is_empty() {
            return Some(text);
        }
    }
    crate::mime::describe_file_builtin(path, flag == "--mime-type")
}
