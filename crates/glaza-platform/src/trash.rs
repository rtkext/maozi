//! Cross-platform OS Trash matching and Undo restore helpers.

use crate::fs_meta::file_identity;
use anyhow::{Context, Result, ensure};
use std::{
    collections::{HashMap, HashSet},
    fs,
    path::{Path, PathBuf},
};

/// Recorded trashed item location and optional sidecar metadata needed for Undo restore.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrashedMatch {
    pub trashed_path: PathBuf,
    pub original_path: PathBuf,
    /// Path to an XDG Trash `info/<name>.trashinfo` sidecar file on Linux, if present.
    pub xdg_info_path: Option<PathBuf>,
}

/// Snapshot of Trash directory state taken before invoking a Trash operation.
#[derive(Debug, Clone, Default)]
pub struct TrashBeforeSnapshot {
    pub files: HashSet<PathBuf>,
    pub infos: HashSet<PathBuf>,
}

/// Returns the platform Trash files directory (`~/.Trash` on macOS, `$XDG_DATA_HOME/Trash/files` on Linux).
pub fn trash_files_dir() -> Option<PathBuf> {
    #[cfg(target_os = "macos")]
    {
        crate::env::user_home_dir().map(|h| h.join(".Trash"))
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        crate::env::xdg_data_home_dir().map(|d| d.join("Trash").join("files"))
    }
    #[cfg(windows)]
    {
        None
    }
}

/// Returns the XDG Trash `info/` directory on non-macOS Unix platforms.
pub fn trash_info_dir() -> Option<PathBuf> {
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        crate::env::xdg_data_home_dir().map(|d| d.join("Trash").join("info"))
    }
    #[cfg(not(all(unix, not(target_os = "macos"))))]
    {
        None
    }
}

/// Reads all immediate entries in `dir` as a set of paths (ignoring permission errors).
pub fn snapshot_dir_entries(dir: &Path) -> HashSet<PathBuf> {
    fs::read_dir(dir)
        .ok()
        .into_iter()
        .flatten()
        .filter_map(|e| e.ok().map(|entry| entry.path()))
        .collect()
}

/// Captures a snapshot of the OS Trash directory prior to deletion.
pub fn snapshot_trash_before() -> TrashBeforeSnapshot {
    let files = trash_files_dir()
        .map(|d| snapshot_dir_entries(&d))
        .unwrap_or_default();
    let infos = trash_info_dir()
        .map(|d| snapshot_dir_entries(&d))
        .unwrap_or_default();
    TrashBeforeSnapshot { files, infos }
}

/// Maps every entry in `dir` to its OS file identity `(dev_or_vol, ino_or_index)`.
pub fn map_dir_identities(dir: &Path) -> HashMap<(u64, u64), PathBuf> {
    let mut map = HashMap::new();
    if let Ok(entries) = fs::read_dir(dir) {
        for entry in entries.flatten() {
            let p = entry.path();
            if let Some(id) = file_identity(&p) {
                map.insert(id, p);
            }
        }
    }
    map
}

fn percent_decode(raw: &str) -> String {
    let bytes = raw.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && let (Some(hi), Some(lo)) = (hex_val(bytes[i + 1]), hex_val(bytes[i + 2]))
        {
            out.push((hi << 4) | lo);
            i += 3;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

/// Parses an XDG `.trashinfo` file's `Path=` value (`[Trash Info]` section).
pub(crate) fn parse_xdg_trashinfo_path(contents: &str, info_dir: &Path) -> Option<PathBuf> {
    let mut in_header = false;
    for raw_line in contents.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if line.starts_with('[') {
            in_header = line == "[Trash Info]";
            continue;
        }
        if in_header && let Some(val) = line.strip_prefix("Path=") {
            let decoded = percent_decode(val.trim());
            if decoded.is_empty() {
                return None;
            }
            let pb = PathBuf::from(&decoded);
            if pb.is_absolute() {
                return Some(pb);
            }
            // Relative Path= in XDG Trash is relative to the top trash directory (parent of Trash/).
            let top_dir = info_dir.parent().and_then(Path::parent);
            return Some(top_dir.map_or(pb.clone(), |top| top.join(&pb)));
        }
    }
    None
}

fn build_xdg_info_lookup(
    files_dir: &Path,
    info_dir: &Path,
    before_infos: &HashSet<PathBuf>,
) -> HashMap<PathBuf, (PathBuf, PathBuf)> {
    let mut by_original = HashMap::new();
    for info_path in snapshot_dir_entries(info_dir).difference(before_infos) {
        let Some(fname) = info_path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        let Some(item_name) = fname.strip_suffix(".trashinfo") else {
            continue;
        };
        let Ok(raw) = fs::read_to_string(info_path) else {
            continue;
        };
        let Some(orig_path) = parse_xdg_trashinfo_path(&raw, info_dir) else {
            continue;
        };
        let trashed_path = files_dir.join(item_name);
        if trashed_path.symlink_metadata().is_ok() {
            by_original.insert(orig_path, (trashed_path, info_path.clone()));
        }
    }
    by_original
}

/// Matches newly-trashed items against `removed` paths using XDG `.trashinfo`, file identity, or filename.
pub fn match_trashed_items(
    removed: &[(PathBuf, Option<(u64, u64)>)],
    before: &TrashBeforeSnapshot,
) -> Vec<TrashedMatch> {
    let Some(files_dir) = trash_files_dir() else {
        return Vec::new();
    };
    let info_dir = trash_info_dir();
    match_trashed_items_in(&files_dir, info_dir.as_deref(), removed, before)
}

pub(crate) fn match_trashed_items_in(
    files_dir: &Path,
    info_dir: Option<&Path>,
    removed: &[(PathBuf, Option<(u64, u64)>)],
    before: &TrashBeforeSnapshot,
) -> Vec<TrashedMatch> {
    let xdg_by_orig = info_dir
        .filter(|d| d.is_dir())
        .map(|d| build_xdg_info_lookup(files_dir, d, &before.infos))
        .unwrap_or_default();

    let id_map = map_dir_identities(files_dir);
    let mut new_in_trash: Vec<PathBuf> = snapshot_dir_entries(files_dir)
        .difference(&before.files)
        .cloned()
        .collect();
    // Sort newest first for fallback matching when moved across filesystems.
    new_in_trash.sort_by_key(|p| {
        fs::symlink_metadata(p)
            .and_then(|m| m.modified())
            .ok()
    });
    new_in_trash.reverse();

    let mut used = HashSet::new();
    let mut matches = Vec::new();

    for (orig, opt_id) in removed {
        if let Some((trashed_path, info_path)) = xdg_by_orig.get(orig)
            && !used.contains(trashed_path)
        {
            used.insert(trashed_path.clone());
            matches.push(TrashedMatch {
                trashed_path: trashed_path.clone(),
                original_path: orig.clone(),
                xdg_info_path: Some(info_path.clone()),
            });
            continue;
        }

        let xdg_info_for = |trashed: &Path| -> Option<PathBuf> {
            let dir = info_dir?;
            let name = trashed.file_name()?.to_str()?;
            let cand = dir.join(format!("{name}.trashinfo"));
            cand.is_file().then_some(cand)
        };

        if let Some(id) = opt_id
            && let Some(trashed) = id_map.get(id)
            && !used.contains(trashed)
        {
            used.insert(trashed.clone());
            matches.push(TrashedMatch {
                trashed_path: trashed.clone(),
                original_path: orig.clone(),
                xdg_info_path: xdg_info_for(trashed),
            });
            continue;
        }

        // On macOS without Full Disk Access, `read_dir("~/.Trash")` fails with EPERM while
        // direct stat/rename on `~/.Trash/<name>` succeeds — match exact path by `(dev, ino)`!
        if let Some(file_name) = orig.file_name() {
            let direct = files_dir.join(file_name);
            if !used.contains(&direct)
                && direct.symlink_metadata().is_ok()
                && let Some(id) = opt_id
                && file_identity(&direct) == Some(*id)
            {
                used.insert(direct.clone());
                matches.push(TrashedMatch {
                    trashed_path: direct.clone(),
                    original_path: orig.clone(),
                    xdg_info_path: xdg_info_for(&direct),
                });
                continue;
            }
        }

        let Some(stem) = orig.file_stem().and_then(|s| s.to_str()) else {
            continue;
        };
        if let Some(found) = new_in_trash.iter().find(|cand| {
            !used.contains(*cand)
                && cand
                    .file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|n| n.starts_with(stem))
        }) {
            used.insert(found.clone());
            matches.push(TrashedMatch {
                trashed_path: found.clone(),
                original_path: orig.clone(),
                xdg_info_path: xdg_info_for(found),
            });
        }
    }

    matches
}

fn ensure_restorable(item: &TrashedMatch) -> Result<()> {
    ensure!(
        item.trashed_path.symlink_metadata().is_ok(),
        "Trashed item no longer exists: {}",
        item.trashed_path.display()
    );
    ensure!(
        item.original_path.symlink_metadata().is_err(),
        "Cannot restore, path already exists: {}",
        item.original_path.display()
    );
    Ok(())
}

fn move_trashed_to_original(item: &TrashedMatch) -> Result<()> {
    if let Some(parent) = item.original_path.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::rename(&item.trashed_path, &item.original_path).with_context(|| {
        format!(
            "Could not restore {} to {}",
            item.trashed_path.display(),
            item.original_path.display()
        )
    })?;
    if let Some(info_path) = &item.xdg_info_path {
        let _ = fs::remove_file(info_path);
    }
    Ok(())
}

/// Restores a previously trashed item to its original path and removes any XDG `.trashinfo` sidecar.
pub fn restore_trashed_item(item: &TrashedMatch) -> Result<()> {
    ensure_restorable(item)?;
    move_trashed_to_original(item)
}

/// Validates every item first and restores all matched items, returning the first restored original path.
pub fn restore_trashed_batch(items: &[TrashedMatch]) -> Result<Option<PathBuf>> {
    for item in items {
        ensure_restorable(item)?;
    }
    for item in items {
        move_trashed_to_original(item)?;
    }
    Ok(items.first().map(|item| item.original_path.clone()))
}

#[cfg(test)]
mod tests {
    use super::{
        TrashBeforeSnapshot, match_trashed_items_in, parse_xdg_trashinfo_path,
        restore_trashed_item,
    };
    use std::fs;

    #[test]
    fn matches_and_restores_xdg_trash_with_trashinfo_cleanup() {
        let root = tempfile::tempdir().unwrap();
        let files_dir = root.path().join("Trash").join("files");
        let info_dir = root.path().join("Trash").join("info");
        let work_dir = root.path().join("work");
        fs::create_dir_all(&files_dir).unwrap();
        fs::create_dir_all(&info_dir).unwrap();
        fs::create_dir_all(&work_dir).unwrap();

        let orig = work_dir.join("my report.txt");
        let trashed = files_dir.join("my report.2.txt");
        let info_file = info_dir.join("my report.2.txt.trashinfo");
        fs::write(&trashed, b"hello world").unwrap();
        fs::write(
            &info_file,
            format!(
                "[Trash Info]\nPath={}/my%20report.txt\nDeletionDate=2026-12-09T00:15:00\n",
                work_dir.display()
            ),
        )
        .unwrap();

        assert_eq!(
            parse_xdg_trashinfo_path(
                "[Trash Info]\nPath=/tmp/hello%20world.txt\n",
                &info_dir
            ),
            Some(std::path::PathBuf::from("/tmp/hello world.txt"))
        );

        let before = TrashBeforeSnapshot::default();
        let matched = match_trashed_items_in(
            &files_dir,
            Some(&info_dir),
            &[(orig.clone(), None)],
            &before,
        );
        assert_eq!(matched.len(), 1);
        assert_eq!(matched[0].trashed_path, trashed);
        assert_eq!(matched[0].xdg_info_path.as_deref(), Some(info_file.as_path()));

        restore_trashed_item(&matched[0]).unwrap();
        assert!(orig.is_file());
        assert!(!trashed.exists());
        assert!(!info_file.exists());
    }
}
