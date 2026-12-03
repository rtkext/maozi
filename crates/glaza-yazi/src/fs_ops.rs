use anyhow::{Context, Result, ensure};
use std::{
    collections::HashSet,
    fs,
    path::{Path, PathBuf},
};

/// Validates a relative entry name and returns `(trimmed_name, is_directory)`.
pub fn validate_relative_entry_name(name: &str) -> Result<(&str, bool)> {
    let is_dir = name.ends_with('/') || name.ends_with('\\');
    let trimmed = name.trim_end_matches(['/', '\\']).trim();
    ensure!(!trimmed.is_empty(), "Name cannot be empty");
    ensure!(
        !trimmed.starts_with('/') && !trimmed.starts_with('\\'),
        "Path must be relative to the current directory"
    );
    ensure!(
        !trimmed.split(['/', '\\']).any(|seg| seg.is_empty() || seg == "." || seg == ".."),
        "Invalid path segment in name: {name}"
    );
    Ok((trimmed, is_dir))
}

/// Creates a file or directory (when trailing slash is present) under `cwd`.
pub fn create_entry_on_disk(cwd: &Path, raw_name: &str) -> Result<PathBuf> {
    let (trimmed, is_dir) = validate_relative_entry_name(raw_name)?;
    let target = cwd.join(trimmed);
    ensure!(!target.exists(), "Already exists: {}", target.display());
    if is_dir {
        fs::create_dir_all(&target)
            .with_context(|| format!("Could not create folder {}", target.display()))?;
    } else {
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent)
                .with_context(|| format!("Could not create parent folder {}", parent.display()))?;
        }
        fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&target)
            .with_context(|| format!("Could not create file {}", target.display()))?;
    }
    Ok(target)
}

/// Renames an entry on disk within its parent directory.
pub fn rename_entry_on_disk(from: &Path, new_name: &str) -> Result<PathBuf> {
    let clean = new_name.trim();
    ensure!(!clean.is_empty(), "New name cannot be empty");
    ensure!(
        !clean.contains('/') && !clean.contains('\\') && clean != "." && clean != "..",
        "New name must be a valid single filename"
    );
    ensure!(from.exists(), "Source does not exist: {}", from.display());
    let parent = from.parent().context("Source has no parent directory")?;
    let target = parent.join(clean);
    if target != from {
        ensure!(!target.exists(), "Target already exists: {}", target.display());
        fs::rename(from, &target)
            .with_context(|| format!("Could not rename {} to {}", from.display(), target.display()))?;
    }
    Ok(target)
}

/// Returns filenames from `yanked` that already exist in `dest_dir` (excluding same-directory items).
pub fn find_paste_conflicts(dest_dir: &Path, yanked: &[String]) -> Vec<String> {
    let existing: HashSet<String> = fs::read_dir(dest_dir)
        .ok()
        .into_iter()
        .flatten()
        .filter_map(|e| e.ok())
        .filter_map(|e| e.file_name().into_string().ok())
        .collect();

    yanked
        .iter()
        .filter_map(|src| {
            let src_path = Path::new(src);
            let name = src_path.file_name()?.to_string_lossy().into_owned();
            let same_dir = src_path.parent() == Some(dest_dir);
            if !same_dir && existing.contains(&name) {
                Some(name)
            } else {
                None
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::{
        create_entry_on_disk, find_paste_conflicts, rename_entry_on_disk,
        validate_relative_entry_name,
    };
    use std::fs;

    #[test]
    fn validates_and_creates_and_renames_entries() {
        assert_eq!(validate_relative_entry_name("notes.md").unwrap(), ("notes.md", false));
        assert_eq!(validate_relative_entry_name("src/nested/").unwrap(), ("src/nested", true));
        assert!(validate_relative_entry_name("").is_err());
        assert!(validate_relative_entry_name("/abs/path").is_err());
        assert!(validate_relative_entry_name("../escape").is_err());

        let root = tempfile::tempdir().unwrap();
        let file = create_entry_on_disk(root.path(), "sub/hello.txt").unwrap();
        assert!(file.is_file());
        let dir = create_entry_on_disk(root.path(), "folder/").unwrap();
        assert!(dir.is_dir());
        assert!(create_entry_on_disk(root.path(), "folder/").is_err());

        let renamed = rename_entry_on_disk(&file, "world.txt").unwrap();
        assert!(renamed.is_file());
        assert!(!file.exists());
        assert!(rename_entry_on_disk(&renamed, "../bad").is_err());
    }

    #[test]
    fn detects_paste_conflicts() {
        let root = tempfile::tempdir().unwrap();
        let dest = root.path().join("dest");
        let src = root.path().join("src");
        fs::create_dir_all(&dest).unwrap();
        fs::create_dir_all(&src).unwrap();
        fs::write(dest.join("a.txt"), "old").unwrap();
        fs::write(src.join("a.txt"), "new").unwrap();
        fs::write(src.join("b.txt"), "new").unwrap();

        let conflicts = find_paste_conflicts(
            &dest,
            &[
                src.join("a.txt").to_string_lossy().into_owned(),
                src.join("b.txt").to_string_lossy().into_owned(),
                dest.join("a.txt").to_string_lossy().into_owned(),
            ],
        );
        assert_eq!(conflicts, vec!["a.txt"]);
    }
}
