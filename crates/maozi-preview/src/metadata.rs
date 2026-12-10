//! File metadata inspection and size formatting.

use crate::{
    model::{FileMetadata, MAX_CHECKSUM_BYTES},
    sha256::short_sha256_file,
};
use anyhow::{Context, Result, ensure};
use maozi_platform::{
    fs_meta::{default_app_for_path, format_system_time_meta, format_unix_perms},
    is_disk_image_path, is_image_metadata_path, is_office_path, is_pdf_path, is_svg_path,
    is_video_path, read_disk_image_metadata_rows, read_image_metadata_rows,
    read_office_metadata_rows, read_pdf_metadata_rows, read_svg_metadata_rows, read_video_probe,
};
use std::{fs, path::Path};

/// Reads file or directory metadata for an absolute path.
pub fn read_metadata(path_str: &str, perm_hint: Option<&str>) -> Result<FileMetadata> {
    let path = Path::new(path_str);
    ensure!(path.is_absolute(), "Metadata path must be absolute");
    let link_meta = fs::symlink_metadata(path)
        .with_context(|| format!("Cannot read metadata for {}", path.display()))?;
    let meta = fs::metadata(path).unwrap_or_else(|_| link_meta.clone());
    let is_dir = meta.is_dir();

    let kind = if is_dir {
        "Folder".to_owned()
    } else {
        path.extension()
            .and_then(|e| e.to_str())
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
            .unwrap_or_else(|| "file".to_owned())
    };

    let size_text = if is_dir {
        "—".to_owned()
    } else {
        format_meta_size(meta.len())
    };

    let created = meta
        .created()
        .ok()
        .map(format_system_time_meta)
        .unwrap_or_else(|| "—".to_owned());
    let modified = meta
        .modified()
        .ok()
        .map(format_system_time_meta)
        .unwrap_or_else(|| "—".to_owned());

    let perms = perm_hint
        .map(|p| {
            p.strip_prefix(['-', 'd', 'l', 'c', 'b', 'p', 's'])
                .unwrap_or(p)
                .to_owned()
        })
        .unwrap_or_else(|| format_unix_perms(&meta));

    let opens_with = if is_dir {
        None
    } else {
        default_app_for_path(path)
    };

    let checksum = if is_dir {
        None
    } else if meta.len() > MAX_CHECKSUM_BYTES {
        Some("— (>32MB)".to_owned())
    } else {
        short_sha256_file(path).ok()
    };

    let image_rows = if !is_dir && is_svg_path(path) {
        read_svg_metadata_rows(path)
    } else if !is_dir && is_image_metadata_path(path) {
        let mut rows = read_image_metadata_rows(path);
        if rows.is_empty()
            && let Ok((w, h)) = image::image_dimensions(path)
        {
            rows.push(("DIMENSIONS".to_owned(), format!("{w}×{h}")));
            rows.push((
                "MEGAPIXELS".to_owned(),
                format!("{:.1} MP", (w as f64 * h as f64) / 1_000_000.0),
            ));
        }
        rows
    } else {
        Vec::new()
    };

    let video_rows = if !is_dir && is_video_path(path) {
        read_video_probe(path).map(|p| p.rows).unwrap_or_default()
    } else {
        Vec::new()
    };

    let document_rows = if !is_dir && is_pdf_path(path) {
        read_pdf_metadata_rows(path)
    } else if !is_dir && is_office_path(path) {
        read_office_metadata_rows(path)
    } else {
        Vec::new()
    };

    let disk_image_rows = if !is_dir && is_disk_image_path(path) {
        read_disk_image_metadata_rows(path)
    } else {
        Vec::new()
    };

    Ok(FileMetadata {
        kind,
        size_text,
        created,
        modified,
        path: path_str.to_owned(),
        perms,
        opens_with,
        checksum,
        image_rows,
        video_rows,
        document_rows,
        disk_image_rows,
    })
}

/// Formats a byte count into a compact human-readable size string.
pub fn format_meta_size(bytes: u64) -> String {
    if bytes < 1024 {
        return format!("{bytes}B");
    }
    let units = ["KB", "MB", "GB", "TB"];
    let mut val = bytes as f64 / 1024.0;
    let mut u = 0usize;
    while val >= 1024.0 && u < units.len() - 1 {
        val /= 1024.0;
        u += 1;
    }
    if val >= 10.0 {
        format!("{}{}", val.round() as u64, units[u])
    } else {
        format!("{val:.1}{}", units[u])
    }
}
