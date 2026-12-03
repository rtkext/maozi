//! macOS Quick Look (`qlmanage -p`) process management.

use anyhow::{Context, Result, ensure};
use std::{
    path::Path,
    process::Stdio,
    sync::Mutex,
};

/// Handle to a running `qlmanage -p` Quick Look preview process.
pub struct QuickLookHandle {
    path: String,
    child: std::process::Child,
}

impl QuickLookHandle {
    /// Returns `true` if the Quick Look child process is still running.
    pub fn is_running(&mut self) -> bool {
        matches!(self.child.try_wait(), Ok(None))
    }

    /// Terminates and reaps the Quick Look child process if it is still running.
    pub fn stop(&mut self) {
        if self.is_running() {
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
    }
}

impl Drop for QuickLookHandle {
    fn drop(&mut self) {
        self.stop();
    }
}

/// Toggles macOS Quick Look preview for `path_str`, returning `"opened"`, `"closed"`, or `"unsupported"`.
pub fn toggle_quick_look(
    slot: &Mutex<Option<QuickLookHandle>>,
    path_str: &str,
) -> Result<&'static str> {
    let path = Path::new(path_str);
    ensure!(path.is_absolute() && path.exists(), "Path does not exist: {path_str}");

    if !cfg!(target_os = "macos") {
        return Ok("unsupported");
    }

    let mut guard = slot.lock().map_err(|e| anyhow::anyhow!("{e}"))?;
    if let Some(mut prev) = guard.take() {
        let was_same_running = prev.path == path_str && prev.is_running();
        prev.stop();
        if was_same_running {
            return Ok("closed");
        }
    }

    let child = std::process::Command::new("qlmanage")
        .arg("-p")
        .arg(path)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .context("Could not start macOS Quick Look (qlmanage)")?;

    *guard = Some(QuickLookHandle {
        path: path_str.to_owned(),
        child,
    });
    Ok("opened")
}
