use glaza_platform::fs_meta::{file_identity, trash_directory};
use std::{
    collections::{HashMap, HashSet, VecDeque},
    fs,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};

const MAX_UNDO_ENTRIES: usize = 50;

#[derive(Debug, Clone)]
pub(crate) enum UndoEntry {
    RestoreFromTrash {
        items: Vec<(PathBuf, PathBuf)>,
        cwd: PathBuf,
        label: String,
    },
    RenameBack {
        from: PathBuf,
        to: PathBuf,
        cwd: PathBuf,
        label: String,
    },
    RenameBatchBack {
        pairs: Vec<(PathBuf, PathBuf)>,
        cwd: PathBuf,
        label: String,
    },
    TrashPaths {
        paths: Vec<PathBuf>,
        cwd: PathBuf,
        label: String,
    },
    MoveBack {
        moves: Vec<(PathBuf, PathBuf)>,
        cwd: PathBuf,
        label: String,
    },
}

#[derive(Clone, Default)]
pub(crate) struct UndoStack(Arc<Mutex<VecDeque<UndoEntry>>>);

impl UndoStack {
    pub(crate) fn new() -> Self {
        Self::default()
    }

    pub(crate) fn has_undo(&self) -> bool {
        self.0.lock().is_ok_and(|s| !s.is_empty())
    }

    pub(crate) fn push(&self, entry: UndoEntry) {
        if let Ok(mut stack) = self.0.lock() {
            stack.push_back(entry);
            if stack.len() > MAX_UNDO_ENTRIES {
                stack.pop_front();
            }
        }
    }

    pub(crate) fn pop(&self) -> Option<UndoEntry> {
        self.0.lock().ok().and_then(|mut s| s.pop_back())
    }
}

pub(crate) fn snapshot_dir_entries(dir: &Path) -> HashSet<PathBuf> {
    fs::read_dir(dir)
        .ok()
        .into_iter()
        .flatten()
        .filter_map(|e| e.ok().map(|entry| entry.path()))
        .collect()
}

pub(crate) fn snapshot_trash_dir() -> HashSet<PathBuf> {
    trash_directory()
        .map(|dir| snapshot_dir_entries(&dir))
        .unwrap_or_default()
}

pub(crate) fn map_dir_inodes(dir: &Path) -> HashMap<(u64, u64), PathBuf> {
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

pub(crate) fn match_trashed_entries(
    removed: &[(PathBuf, Option<(u64, u64)>)],
    trash_before: &HashSet<PathBuf>,
) -> Vec<(PathBuf, PathBuf)> {
    let Some(trash_dir) = trash_directory() else {
        return Vec::new();
    };
    match_trashed_entries_in(&trash_dir, removed, trash_before)
}

pub(crate) fn match_trashed_entries_in(
    trash_dir: &Path,
    removed: &[(PathBuf, Option<(u64, u64)>)],
    trash_before: &HashSet<PathBuf>,
) -> Vec<(PathBuf, PathBuf)> {
    let ino_map = map_dir_inodes(trash_dir);
    let mut new_in_trash: Vec<PathBuf> = snapshot_dir_entries(trash_dir)
        .difference(trash_before)
        .cloned()
        .collect();
    // Sort newest first for fallback matching when across filesystems.
    new_in_trash.sort_by_key(|p| {
        fs::symlink_metadata(p)
            .and_then(|m| m.modified())
            .ok()
    });
    new_in_trash.reverse();

    let mut used = HashSet::new();
    let mut pairs = Vec::new();
    for (orig, opt_id) in removed {
        if let Some(id) = opt_id
            && let Some(trashed) = ino_map.get(id)
            && !used.contains(trashed)
        {
            used.insert(trashed.clone());
            pairs.push((trashed.clone(), orig.clone()));
            continue;
        }
        // On macOS without Full Disk Access, `read_dir("~/.Trash")` fails with EPERM while
        // direct stat/rename on `~/.Trash/<name>` succeeds — match exact path by `(dev, ino)`!
        if let Some(file_name) = orig.file_name() {
            let direct = trash_dir.join(file_name);
            if !used.contains(&direct)
                && direct.symlink_metadata().is_ok()
                && let Some(id) = opt_id
                && file_identity(&direct) == Some(*id)
            {
                used.insert(direct.clone());
                pairs.push((direct, orig.clone()));
                continue;
            }
        }
        let Some(stem) = orig.file_stem().and_then(|s| s.to_str()) else { continue };
        if let Some(found) = new_in_trash.iter().find(|cand| {
            !used.contains(*cand)
                && cand
                    .file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|n| n.starts_with(stem))
        }) {
            used.insert(found.clone());
            pairs.push((found.clone(), orig.clone()));
        }
    }
    pairs
}

#[cfg(test)]
mod tests {
    use super::{match_trashed_entries, snapshot_dir_entries};
    use glaza_platform::fs_meta::file_identity;
    use std::fs;

    #[test]
    fn file_identity_persists_across_rename() {
        let root = tempfile::tempdir().unwrap();
        let orig = root.path().join("doc.txt");
        let moved = root.path().join("doc_moved.txt");
        fs::write(&orig, "hello").unwrap();
        let id_before = file_identity(&orig).unwrap();
        fs::rename(&orig, &moved).unwrap();
        assert_eq!(file_identity(&moved).unwrap(), id_before);

        // Verify snapshot helpers behave cleanly on temp dirs.
        assert!(snapshot_dir_entries(root.path()).contains(&moved));
        let _ = match_trashed_entries(&[(orig, Some(id_before))], &snapshot_dir_entries(root.path()));
    }
}
