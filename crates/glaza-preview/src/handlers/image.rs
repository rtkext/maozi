//! Image decoding and downscaling preview handler (including HEIC, DNG/RAW, and SVG).

use crate::{
    loader::is_cancelled,
    model::{MAX_IMAGE_BYTES, MAX_PREVIEW_IMAGE_DIM, PreviewData},
};
use glaza_platform::{
    decode_image_with_platform, is_svg_path, parse_svg_dimensions_str, render_svg_to_png_bytes,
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

fn prefers_platform_decoder(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|ext| {
            matches!(
                ext.to_ascii_lowercase().as_str(),
                "heic"
                    | "heif"
                    | "hif"
                    | "avif"
                    | "tif"
                    | "tiff"
                    | "dng"
                    | "cr2"
                    | "nef"
                    | "arw"
                    | "raf"
                    | "rw2"
                    | "orf"
                    | "pef"
                    | "srw"
            )
        })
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

    if is_svg_path(path) {
        let png = render_svg_to_png_bytes(path, MAX_PREVIEW_IMAGE_DIM)?;
        if is_cancelled(seq, latest_seq) {
            return Some(PreviewData::Cancelled);
        }
        let decoded = image::load_from_memory(&png).ok()?;
        let rgba = decoded.to_rgba8();
        let (tex_width, tex_height) = (rgba.width() as usize, rgba.height() as usize);
        let (orig_width, orig_height) = fs::read_to_string(path)
            .ok()
            .and_then(|src| parse_svg_dimensions_str(&src))
            .unwrap_or((tex_width, tex_height));
        return Some(PreviewData::Image {
            mime: mime.to_owned(),
            orig_width,
            orig_height,
            tex_width,
            tex_height,
            rgba: rgba.into_raw(),
            total_bytes,
        });
    }

    if prefers_platform_decoder(path) {
        let dec = decode_image_with_platform(path, MAX_PREVIEW_IMAGE_DIM)?;
        if is_cancelled(seq, latest_seq) {
            return Some(PreviewData::Cancelled);
        }
        return Some(PreviewData::Image {
            mime: mime.to_owned(),
            orig_width: dec.orig_width,
            orig_height: dec.orig_height,
            tex_width: dec.tex_width,
            tex_height: dec.tex_height,
            rgba: dec.rgba,
            total_bytes,
        });
    }

    let bytes = fs::read(path).ok()?;
    if is_cancelled(seq, latest_seq) {
        return Some(PreviewData::Cancelled);
    }
    if let Ok(decoded) = image::load_from_memory(&bytes) {
        if is_cancelled(seq, latest_seq) {
            return Some(PreviewData::Cancelled);
        }
        let orig_width = decoded.width() as usize;
        let orig_height = decoded.height() as usize;
        let scaled =
            if decoded.width() > MAX_PREVIEW_IMAGE_DIM || decoded.height() > MAX_PREVIEW_IMAGE_DIM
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
        return Some(PreviewData::Image {
            mime: mime.to_owned(),
            orig_width,
            orig_height,
            tex_width,
            tex_height,
            rgba: rgba.into_raw(),
            total_bytes,
        });
    }

    // Fallback to OS ImageIO (e.g. CMYK JPEG or extended formats).
    let dec = decode_image_with_platform(path, MAX_PREVIEW_IMAGE_DIM)?;
    if is_cancelled(seq, latest_seq) {
        return Some(PreviewData::Cancelled);
    }
    Some(PreviewData::Image {
        mime: mime.to_owned(),
        orig_width: dec.orig_width,
        orig_height: dec.orig_height,
        tex_width: dec.tex_width,
        tex_height: dec.tex_height,
        rgba: dec.rgba,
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
        "heic" | "heif" | "hif" => Some("image/heic"),
        "avif" => Some("image/avif"),
        "tif" | "tiff" => Some("image/tiff"),
        "dng" => Some("image/x-adobe-dng"),
        "cr2" | "nef" | "arw" | "raf" | "rw2" | "orf" | "pef" | "srw" => Some("image/x-raw"),
        "svg" | "svgz" => Some("image/svg+xml"),
        _ => None,
    }
}
