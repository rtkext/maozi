//! Office document preview handler (native multi-page PDF pagination, text/table extraction, thumbnail fallback).

use crate::{handlers::pdf::read_pdf_bytes_preview, loader::is_cancelled, model::PreviewData};
use maozi_platform::{OfficePreviewContent, extract_office_preview};
use std::{
    path::Path,
    sync::{Arc, atomic::AtomicU64},
};

/// Extracts formatted paginated PDF (`doc/docx/rtf/odt`), readable text/tables (`PreviewData::Document`),
/// or a cover thumbnail (`PreviewData::Image`).
pub fn read_office_preview(
    path: &Path,
    total_bytes: u64,
    seq: u64,
    latest_seq: Option<&AtomicU64>,
    max_text_bytes: usize,
    max_text_lines: usize,
    max_dim: u32,
) -> Option<PreviewData> {
    if is_cancelled(seq, latest_seq) {
        return Some(PreviewData::Cancelled);
    }
    let extracted = extract_office_preview(path, max_text_bytes, max_dim)?;
    if is_cancelled(seq, latest_seq) {
        return Some(PreviewData::Cancelled);
    }

    match extracted {
        OfficePreviewContent::PdfBytes { pdf_bytes } => {
            read_pdf_bytes_preview(Arc::new(pdf_bytes), 1, total_bytes, seq, latest_seq, max_dim)
        }
        OfficePreviewContent::Text {
            format_label,
            content,
        } => {
            let mut lines_out = String::new();
            let mut line_count = 0usize;
            let mut truncated = false;
            for (idx, line) in content.split_inclusive('\n').enumerate() {
                if idx >= max_text_lines {
                    truncated = true;
                    break;
                }
                lines_out.push_str(line);
                line_count += 1;
            }
            if line_count == 0 && !content.is_empty() {
                lines_out = content;
                line_count = 1;
            }
            Some(PreviewData::Document {
                format: format_label,
                content: lines_out,
                lines: line_count,
                total_bytes,
                truncated,
            })
        }
        OfficePreviewContent::ThumbnailPng { mime, png_bytes } => {
            let decoded = image::load_from_memory(&png_bytes).ok()?;
            let rgba = decoded.to_rgba8();
            let (tex_width, tex_height) = (rgba.width() as usize, rgba.height() as usize);
            Some(PreviewData::Image {
                mime,
                orig_width: tex_width,
                orig_height: tex_height,
                tex_width,
                tex_height,
                rgba: rgba.into_raw(),
                total_bytes,
            })
        }
    }
}
