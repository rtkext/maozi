//! Asynchronous preview dispatcher across directory, image, archive, text, and binary handlers.

use crate::{
    handlers,
    model::{PreviewData, PreviewLimits},
};
use anyhow::{Context, Result, ensure};
use glaza_platform::archive::{archive_format, list_archive_entries};
use std::{
    fs,
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
};

pub(crate) fn is_cancelled(seq: u64, latest_seq: Option<&AtomicU64>) -> bool {
    latest_seq.is_some_and(|cur| cur.load(Ordering::Relaxed) != seq)
}

/// Loads a specific 1-based page of a PDF file (or paginated in-memory Office PDF) for Quick Look.
pub async fn read_pdf_page_with_limits(
    path_str: &str,
    page: usize,
    seq: u64,
    latest_seq: Option<Arc<AtomicU64>>,
    limits: PreviewLimits,
) -> Result<PreviewData> {
    read_pdf_page_from_source(path_str, None, page, seq, latest_seq, limits).await
}

/// Loads `page` (1-based) from `source_pdf_bytes` if provided, or from disk `path_str`.
pub async fn read_pdf_page_from_source(
    path_str: &str,
    source_pdf_bytes: Option<Arc<Vec<u8>>>,
    page: usize,
    seq: u64,
    latest_seq: Option<Arc<AtomicU64>>,
    limits: PreviewLimits,
) -> Result<PreviewData> {
    if is_cancelled(seq, latest_seq.as_deref()) {
        return Ok(PreviewData::Cancelled);
    }
    let path = Path::new(path_str);
    ensure!(path.is_absolute(), "PDF path must be absolute");
    let meta = fs::metadata(path).with_context(|| format!("Cannot inspect {}", path.display()))?;
    let total_bytes = meta.len();
    let pdf_path = path.to_path_buf();
    let pdf_dim = limits.max_pdf_dim;
    if let Some(pdf_preview) = tokio::task::spawn_blocking(move || {
        if let Some(bytes) = source_pdf_bytes {
            handlers::pdf::read_pdf_bytes_preview(
                bytes,
                page,
                total_bytes,
                seq,
                latest_seq.as_deref(),
                pdf_dim,
            )
        } else {
            handlers::pdf::read_pdf_preview(
                &pdf_path,
                page,
                total_bytes,
                seq,
                latest_seq.as_deref(),
                pdf_dim,
            )
        }
    })
    .await
    .context("PDF preview worker panicked")?
    {
        return Ok(pdf_preview);
    }
    handlers::binary::read_binary_preview(path, path_str, total_bytes, limits.max_hex_bytes).await
}

/// Loads a preview payload using default size/line limits.
pub async fn read_preview(
    path_str: &str,
    show_hidden: bool,
    seq: u64,
    latest_seq: Option<Arc<AtomicU64>>,
) -> Result<PreviewData> {
    read_preview_with_limits(
        path_str,
        show_hidden,
        seq,
        latest_seq,
        PreviewLimits::default(),
    )
    .await
}

/// Loads a preview payload for an absolute path honoring `limits` and `seq` / `latest_seq` cancellation.
pub async fn read_preview_with_limits(
    path_str: &str,
    show_hidden: bool,
    seq: u64,
    latest_seq: Option<Arc<AtomicU64>>,
    limits: PreviewLimits,
) -> Result<PreviewData> {
    if is_cancelled(seq, latest_seq.as_deref()) {
        return Ok(PreviewData::Cancelled);
    }

    let path = Path::new(path_str);
    ensure!(path.is_absolute(), "Preview path must be absolute");
    let meta = fs::symlink_metadata(path)
        .with_context(|| format!("Cannot inspect {}", path.display()))?;

    let target_meta = if meta.file_type().is_symlink() {
        match fs::metadata(path) {
            Ok(m) => m,
            Err(_) => {
                return Ok(PreviewData::Empty {
                    message: "Broken symbolic link".to_owned(),
                });
            }
        }
    } else {
        meta
    };

    if target_meta.is_dir() {
        return handlers::directory::read_directory_preview(path, show_hidden);
    }

    let total_bytes = target_meta.len();
    if total_bytes == 0 {
        return Ok(PreviewData::Empty {
            message: "Empty file (0 B)".to_owned(),
        });
    }

    if glaza_platform::is_pdf_path(path) {
        let pdf_path = path.to_path_buf();
        let latest_owned = latest_seq.clone();
        let pdf_dim = limits.max_pdf_dim;
        if let Some(pdf_preview) = tokio::task::spawn_blocking(move || {
            handlers::pdf::read_pdf_preview(
                &pdf_path,
                1,
                total_bytes,
                seq,
                latest_owned.as_deref(),
                pdf_dim,
            )
        })
        .await
        .context("PDF preview worker panicked")?
        {
            return Ok(pdf_preview);
        }
    }

    if glaza_platform::is_video_path(path) {
        let vid_path = path.to_path_buf();
        let latest_owned = latest_seq.clone();
        let vid_dim = limits.max_image_dim;
        if let Some(vid_preview) = tokio::task::spawn_blocking(move || {
            handlers::video::read_video_preview_with_dim(
                &vid_path,
                total_bytes,
                seq,
                latest_owned.as_deref(),
                vid_dim,
            )
        })
        .await
        .context("Video preview worker panicked")?
        {
            return Ok(vid_preview);
        }
    }

    if handlers::image::is_supported_image_within_limit(path, total_bytes, limits.max_image_bytes) {
        let img_path = path.to_path_buf();
        let latest_owned = latest_seq.clone();
        let img_limit = limits.max_image_bytes;
        let img_dim = limits.max_image_dim;
        if let Some(img_preview) = tokio::task::spawn_blocking(move || {
            handlers::image::read_image_preview_with_limits(
                &img_path,
                total_bytes,
                seq,
                latest_owned.as_deref(),
                img_limit,
                img_dim,
            )
        })
        .await
        .context("Image preview worker panicked")?
        {
            return Ok(img_preview);
        }
    }

    if let Some(format) = archive_format(path)
        && let Some((entries, truncated)) = list_archive_entries(path, format).await
    {
        return Ok(PreviewData::Archive {
            format: format.to_owned(),
            entries,
            total_bytes,
            truncated,
        });
    }

    if glaza_platform::is_office_path(path) {
        let office_path = path.to_path_buf();
        let latest_owned = latest_seq.clone();
        let doc_bytes = limits.max_text_bytes;
        let doc_lines = limits.max_text_lines;
        let doc_dim = limits.max_pdf_dim;
        if let Some(doc_preview) = tokio::task::spawn_blocking(move || {
            handlers::office::read_office_preview(
                &office_path,
                total_bytes,
                seq,
                latest_owned.as_deref(),
                doc_bytes,
                doc_lines,
                doc_dim,
            )
        })
        .await
        .context("Office preview worker panicked")?
        {
            return Ok(doc_preview);
        }
    }

    if is_cancelled(seq, latest_seq.as_deref()) {
        return Ok(PreviewData::Cancelled);
    }

    if let Some(text_preview) = handlers::text::read_text_preview_with_limit(
        path,
        total_bytes,
        limits.max_text_bytes,
        limits.max_text_lines,
    )? {
        return Ok(text_preview);
    }

    handlers::binary::read_binary_preview(path, path_str, total_bytes, limits.max_hex_bytes).await
}
