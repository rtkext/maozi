//! Directory listing preview handler.

use crate::model::{MAX_DIR_ITEMS, PreviewData, PreviewDirItem};
use anyhow::{Context, Result};
use std::{fs, path::Path};

/// Reads and sorts directory entries for preview display.
pub fn read_directory_preview(path: &Path, show_hidden: bool) -> Result<PreviewData> {
    let mut items = Vec::new();
    let entries = fs::read_dir(path)
        .with_context(|| format!("Could not read directory {}", path.display()))?;
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let hidden = name.starts_with('.');
        if hidden && !show_hidden {
            continue;
        }
        let meta = entry.metadata();
        let dir = meta.as_ref().is_ok_and(|m| m.is_dir());
        let size = meta.as_ref().map_or(0, |m| if m.is_dir() { 0 } else { m.len() });
        items.push(PreviewDirItem {
            name,
            path: entry.path().to_string_lossy().into_owned(),
            dir,
            hidden,
            size,
        });
    }

    items.sort_by(|a, b| {
        b.dir
            .cmp(&a.dir)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });

    let total = items.len();
    let truncated = total > MAX_DIR_ITEMS;
    if truncated {
        items.truncate(MAX_DIR_ITEMS);
    }

    Ok(PreviewData::Directory {
        items,
        total,
        truncated,
    })
}
