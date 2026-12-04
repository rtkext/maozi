//! Image decoding and downscaling preview handler.

use crate::{
    loader::is_cancelled,
    model::{MAX_IMAGE_BYTES, MAX_PREVIEW_IMAGE_DIM, PreviewData},
};
use std::{fs, path::Path, sync::atomic::AtomicU64};

/// Decodes and optionally downscales an image file for preview, returning `None` if unsupported or unreadable.
pub fn read_image_preview(
    path: &Path,
    total_bytes: u64,
    seq: u64,
    latest_seq: Option<&AtomicU64>,
) -> Option<PreviewData> {
    read_image_preview_with_limit(path, total_bytes, seq, latest_seq, MAX_IMAGE_BYTES)
}

/// Returns true if `path` has a supported image extension and fits within `max_bytes`.
pub(crate) fn is_supported_image_within_limit(path: &Path, total_bytes: u64, max_bytes: u64) -> bool {
    image_mime(path).is_some() && total_bytes <= max_bytes
}

/// Decodes and optionally downscales an image file up to `max_bytes`.
pub fn read_image_preview_with_limit(
    path: &Path,
    total_bytes: u64,
    seq: u64,
    latest_seq: Option<&AtomicU64>,
    max_bytes: u64,
) -> Option<PreviewData> {
    let mime = image_mime(path)?;
    if total_bytes > max_bytes {
        return None;
    }
    if is_cancelled(seq, latest_seq) {
        return Some(PreviewData::Cancelled);
    }
    let bytes = fs::read(path).ok()?;
    if is_cancelled(seq, latest_seq) {
        return Some(PreviewData::Cancelled);
    }
    let decoded = image::load_from_memory(&bytes).ok()?;
    if is_cancelled(seq, latest_seq) {
        return Some(PreviewData::Cancelled);
    }
    let orig_width = decoded.width() as usize;
    let orig_height = decoded.height() as usize;
    let scaled = if decoded.width() > MAX_PREVIEW_IMAGE_DIM || decoded.height() > MAX_PREVIEW_IMAGE_DIM
    {
        decoded.resize(
            MAX_PREVIEW_IMAGE_DIM,
            MAX_PREVIEW_IMAGE_DIM,
            image::imageops::FilterType::Triangle,
        )
    } else {
        decoded
    };
    if is_cancelled(seq, latest_seq) {
        return Some(PreviewData::Cancelled);
    }
    let rgba = scaled.to_rgba8();
    let (tex_width, tex_height) = (rgba.width() as usize, rgba.height() as usize);
    Some(PreviewData::Image {
        mime: mime.to_owned(),
        orig_width,
        orig_height,
        tex_width,
        tex_height,
        rgba: rgba.into_raw(),
        total_bytes,
    })
}

fn image_mime(path: &Path) -> Option<&'static str> {
    let ext = path.extension()?.to_str()?.to_ascii_lowercase();
    match ext.as_str() {
        "png" => Some("image/png"),
        "jpg" | "jpeg" => Some("image/jpeg"),
        "gif" => Some("image/gif"),
        "webp" => Some("image/webp"),
        "bmp" => Some("image/bmp"),
        "ico" => Some("image/x-icon"),
        _ => None,
    }
}
