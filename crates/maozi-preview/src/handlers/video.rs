//! First-frame video thumbnail and stream summary handler (MOV, MP4, MKV, WebM, etc.).

use crate::{
    loader::is_cancelled,
    model::{MAX_PREVIEW_IMAGE_DIM, PreviewData},
};
use maozi_platform::{extract_video_first_frame_png, read_video_probe, video_mime};
use std::{path::Path, sync::atomic::AtomicU64};

/// Extracts frame 0 of a video file as RGBA8 using `MAX_PREVIEW_IMAGE_DIM`.
pub fn read_video_preview(
    path: &Path,
    total_bytes: u64,
    seq: u64,
    latest_seq: Option<&AtomicU64>,
) -> Option<PreviewData> {
    read_video_preview_with_dim(path, total_bytes, seq, latest_seq, MAX_PREVIEW_IMAGE_DIM)
}

/// Extracts frame 0 of a video file as RGBA8 downscaled within `max_dim`.
pub fn read_video_preview_with_dim(
    path: &Path,
    total_bytes: u64,
    seq: u64,
    latest_seq: Option<&AtomicU64>,
    max_dim: u32,
) -> Option<PreviewData> {
    let mime = video_mime(path)?;
    if is_cancelled(seq, latest_seq) {
        return Some(PreviewData::Cancelled);
    }

    let png_bytes = extract_video_first_frame_png(path, max_dim.max(64))?;
    if is_cancelled(seq, latest_seq) {
        return Some(PreviewData::Cancelled);
    }

    let decoded = image::load_from_memory(&png_bytes).ok()?;
    if is_cancelled(seq, latest_seq) {
        return Some(PreviewData::Cancelled);
    }

    let rgba = decoded.to_rgba8();
    let (tex_width, tex_height) = (rgba.width() as usize, rgba.height() as usize);
    let probe = read_video_probe(path);
    let orig_width = probe
        .as_ref()
        .filter(|p| p.width > 0)
        .map_or(tex_width, |p| p.width);
    let orig_height = probe
        .as_ref()
        .filter(|p| p.height > 0)
        .map_or(tex_height, |p| p.height);

    Some(PreviewData::Video {
        mime: mime.to_owned(),
        codec: probe.as_ref().and_then(|p| p.codec.clone()),
        duration_text: probe.as_ref().and_then(|p| p.duration_text.clone()),
        orig_width,
        orig_height,
        tex_width,
        tex_height,
        rgba: rgba.into_raw(),
        total_bytes,
    })
}
