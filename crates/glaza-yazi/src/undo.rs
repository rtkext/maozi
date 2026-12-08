use glaza_platform::TrashedMatch;
use std::{
    collections::{HashSet, VecDeque},
    fs,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};

const MAX_UNDO_ENTRIES: usize = 50;

#[derive(Debug, Clone)]
pub(crate) enum UndoEntry {
    RestoreFromTrash {
        items: Vec<TrashedMatch>,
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

#[cfg(test)]
mod tests {
    use super::snapshot_dir_entries;
    use glaza_platform::{TrashBeforeSnapshot, file_identity, match_trashed_items};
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
        let before = TrashBeforeSnapshot {
            files: snapshot_dir_entries(root.path()),
            ..Default::default()
        };
        let _ = match_trashed_items(&[(orig, Some(id_before))], &before);
    }
}
