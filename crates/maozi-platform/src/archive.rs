//! Archive detection, listing, and extraction helpers.

use anyhow::{Context, Result, bail, ensure};
use std::{
    fs,
    path::{Path, PathBuf},
    process::Stdio,
    time::Duration,
};
use tokio::{process::Command, time};

/// Returns the normalized archive format name for supported archive extensions.
pub fn archive_format(path: &Path) -> Option<&'static str> {
    let name = path.file_name()?.to_str()?.to_ascii_lowercase();
    if name.ends_with(".zip") || name.ends_with(".jar") {
        Some("zip")
    } else if name.ends_with(".tar")
        || name.ends_with(".tar.gz")
        || name.ends_with(".tgz")
        || name.ends_with(".tar.bz2")
        || name.ends_with(".tar.xz")
    {
        Some("tar")
    } else if name.ends_with(".7z") {
        Some("7z")
    } else {
        None
    }
}

/// Returns `true` if `path` has a supported archive file extension.
pub fn is_archive_path(path: &Path) -> bool {
    archive_format(path).is_some()
}

/// Extracts `archive` into its parent directory, returning the extracted destination path.
pub fn extract_archive(archive: &Path) -> Result<PathBuf> {
    ensure!(archive.is_file(), "Not a file: {}", archive.display());
    let format = archive_format(archive)
        .with_context(|| format!("Unsupported archive format: {}", archive.display()))?;
    let parent = archive
        .parent()
        .context("Archive has no parent directory")?;

    let tmp = tempfile::Builder::new()
        .prefix(".maozi-extract-")
        .tempdir_in(parent)?;

    match format {
        "zip" => {
            if let Err(pure_err) = crate::zip_reader::extract_zip_to_dir(archive, tmp.path()) {
                let unzip = crate::tools::find_tool("unzip").with_context(|| {
                    format!(
                        "Failed built-in ZIP extraction ({pure_err:#}) and unzip binary not found on PATH"
                    )
                })?;
                let status = std::process::Command::new(unzip)
                    .arg("-q")
                    .arg("-o")
                    .arg(archive)
                    .arg("-d")
                    .arg(tmp.path())
                    .stdin(Stdio::null())
                    .status()
                    .with_context(|| {
                        format!(
                            "Failed to run unzip after built-in ZIP extraction error ({pure_err:#})"
                        )
                    })?;
                ensure!(status.success(), "Archive extraction failed with status {status}");
            }
        }
        "tar" => {
            let tar = crate::tools::find_tool("tar")
                .context("tar binary not found on PATH")?;
            let status = std::process::Command::new(tar)
                .arg("-xf")
                .arg(archive)
                .arg("-C")
                .arg(tmp.path())
                .stdin(Stdio::null())
                .status()
                .context("Failed to run tar")?;
            ensure!(status.success(), "Archive extraction failed with status {status}");
        }
        "7z" => {
            let bin = crate::tools::find_tool("7zz")
                .or_else(|| crate::tools::find_tool("7z"))
                .context("7zz / 7z binary not found on PATH")?;
            let status = std::process::Command::new(&bin)
                .arg("x")
                .arg("-y")
                .arg(format!("-o{}", tmp.path().display()))
                .arg(archive)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .status()
                .with_context(|| format!("Failed to run {}", bin.display()))?;
            ensure!(status.success(), "Archive extraction failed with status {status}");
        }
        _ => bail!("Unsupported archive format: {format}"),
    };

    let mut top_entries: Vec<PathBuf> = fs::read_dir(tmp.path())?
        .filter_map(|e| e.ok().map(|entry| entry.path()))
        .filter(|p| p.file_name().and_then(|n| n.to_str()) != Some("__MACOSX"))
        .collect();

    ensure!(!top_entries.is_empty(), "Archive is empty");

    let dest = if top_entries.len() == 1 {
        let single = top_entries.remove(0);
        let name = single
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("extracted");
        let target = unique_dest_path(parent, name);
        fs::rename(&single, &target)?;
        target
    } else {
        let stem = archive_stem(archive);
        let target = unique_dest_path(parent, &stem);
        fs::create_dir(&target)?;
        for entry in top_entries {
            if let Some(name) = entry.file_name() {
                fs::rename(&entry, target.join(name))?;
            }
        }
        target
    };

    Ok(dest)
}

/// Lists up to 200 entry names in `path` for the given archive `format`.
///
/// Returns `Some((entries, truncated))` on success, or `None` if listing fails or times out.
pub async fn list_archive_entries(path: &Path, format: &str) -> Option<(Vec<String>, bool)> {
    if format == "zip"
        && let Some(listed) = crate::zip_reader::list_zip_entries(path, 200)
    {
        return Some(listed);
    }

    let mut cmd = match format {
        "zip" => {
            let mut c = Command::new(crate::tools::find_tool("zipinfo")?);
            c.arg("-1").arg(path);
            c
        }
        "tar" => {
            let mut c = Command::new(crate::tools::find_tool("tar")?);
            c.arg("-tf").arg(path);
            c
        }
        "7z" => {
            let bin = crate::tools::find_tool("7zz")
                .or_else(|| crate::tools::find_tool("7z"))?;
            let mut c = Command::new(bin);
            c.arg("l").arg("-ba").arg(path);
            c
        }
        _ => return None,
    };

    let out = time::timeout(
        Duration::from_millis(1200),
        cmd.stdin(Stdio::null()).kill_on_drop(true).output(),
    )
    .await
    .ok()?
    .ok()?;

    if !out.status.success() {
        return None;
    }

    let mut entries = Vec::new();
    let mut truncated = false;
    for line in String::from_utf8_lossy(&out.stdout).lines() {
        if entries.len() >= 200 {
            truncated = true;
            break;
        }
        if !line.is_empty() {
            entries.push(line.to_owned());
        }
    }
    Some((entries, truncated))
}

/// Strips known archive extensions to produce a folder stem name.
pub fn archive_stem(path: &Path) -> String {
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("extracted");
    for suffix in [".tar.gz", ".tar.bz2", ".tar.xz", ".tgz", ".tar", ".zip", ".jar", ".7z"] {
        if let Some(stripped) = name.strip_suffix(suffix)
            && !stripped.is_empty()
        {
            return stripped.to_owned();
        }
    }
    path.file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("extracted")
        .to_owned()
}

/// Returns a non-colliding destination path under `dir` based on `base_name`.
pub fn unique_dest_path(dir: &Path, base_name: &str) -> PathBuf {
    let first = dir.join(base_name);
    if !first.exists() {
        return first;
    }
    let p = Path::new(base_name);
    let stem = p.file_stem().and_then(|s| s.to_str()).unwrap_or(base_name);
    let ext = p.extension().and_then(|e| e.to_str());
    for i in 2..=999 {
        let candidate_name = match ext {
            Some(e) => format!("{stem} ({i}).{e}"),
            None => format!("{stem} ({i})"),
        };
        let cand = dir.join(candidate_name);
        if !cand.exists() {
            return cand;
        }
    }
    dir.join(format!("{base_name}-extracted"))
}

#[cfg(test)]
mod tests {
    use super::{extract_archive, is_archive_path};
    use std::{fs, process::Command};

    #[test]
    fn checks_archive_paths_and_extracts_tar() {
        let root = tempfile::tempdir().unwrap();
        let dir = root.path().canonicalize().unwrap();
        let payload_dir = dir.join("bundle");
        fs::create_dir(&payload_dir).unwrap();
        fs::write(payload_dir.join("inside.txt"), "ok").unwrap();

        let tgz = dir.join("bundle.tar.gz");
        let tar_ok = Command::new("tar")
            .args(["-czf", tgz.to_str().unwrap(), "-C", dir.to_str().unwrap(), "bundle"])
            .status()
            .unwrap()
            .success();
        assert!(tar_ok);
        assert!(is_archive_path(&tgz));
        assert!(!is_archive_path(&dir.join("plain.txt")));

        fs::remove_dir_all(&payload_dir).unwrap();
        let extracted = extract_archive(&tgz).unwrap();
        assert!(extracted.join("inside.txt").is_file());
    }
}
