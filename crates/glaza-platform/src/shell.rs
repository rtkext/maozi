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
    describe_file_builtin(path, flag)
}

pub(crate) fn describe_file_builtin(path: &Path, flag: &str) -> Option<String> {
    use std::io::Read;
    let meta = std::fs::symlink_metadata(path).ok()?;
    let want_mime = flag == "--mime-type";
    if meta.is_dir() {
        return Some(if want_mime {
            "inode/directory".to_owned()
        } else {
            "directory".to_owned()
        });
    }
    let mut buf = [0u8; 512];
    let n = std::fs::File::open(path).ok()?.read(&mut buf).ok()?;
    let head = &buf[..n];

    let (mime, desc) = if head.starts_with(b"%PDF-") {
        ("application/pdf", "PDF document")
    } else if head.starts_with(&[0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a]) {
        ("image/png", "PNG image data")
    } else if head.starts_with(&[0xff, 0xd8, 0xff]) {
        ("image/jpeg", "JPEG image data")
    } else if head.starts_with(b"GIF87a") || head.starts_with(b"GIF89a") {
        ("image/gif", "GIF image data")
    } else if head.len() >= 12 && &head[0..4] == b"RIFF" && &head[8..12] == b"WEBP" {
        ("image/webp", "WebP image")
    } else if head.starts_with(&[0x50, 0x4b, 0x03, 0x04]) || head.starts_with(&[0x50, 0x4b, 0x05, 0x06]) {
        ("application/zip", "Zip archive data")
    } else if head.starts_with(&[0x7f, b'E', b'L', b'F']) {
        ("application/x-elf", "ELF binary")
    } else if head.starts_with(&[0xcf, 0xfa, 0xed, 0xfe]) || head.starts_with(&[0xfe, 0xed, 0xfa, 0xcf]) {
        ("application/x-mach-binary", "Mach-O binary")
    } else if head.starts_with(b"MZ") {
        ("application/vnd.microsoft.portable-executable", "PE32 executable")
    } else if n == 0 {
        ("inode/x-empty", "empty")
    } else if !head.contains(&0) && std::str::from_utf8(head).is_ok() {
        ("text/plain", "UTF-8 text")
    } else {
        ("application/octet-stream", "data")
    };
    Some(if want_mime { mime } else { desc }.to_owned())
}
