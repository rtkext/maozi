//! Native PDF page rasterizer preview handler (CoreGraphics on macOS, `pdftoppm` fallback).

use crate::{loader::is_cancelled, model::PreviewData};
use glaza_platform::{PdfRenderOutput, render_pdf_page_png_fallback, render_pdf_page_rgba};
use std::{path::Path, sync::atomic::AtomicU64};

/// Renders `page` (1-based) of a PDF file into `PreviewData::Pdf`, or `PreviewData::Empty` if encrypted.
pub fn read_pdf_preview(
    path: &Path,
    page: usize,
    total_bytes: u64,
    seq: u64,
    latest_seq: Option<&AtomicU64>,
    max_dim: u32,
) -> Option<PreviewData> {
    if is_cancelled(seq, latest_seq) {
        return Some(PreviewData::Cancelled);
    }

    if let Some(output) = render_pdf_page_rgba(path, page, max_dim) {
        if is_cancelled(seq, latest_seq) {
            return Some(PreviewData::Cancelled);
        }
        return match output {
            PdfRenderOutput::Encrypted { page_count } => Some(PreviewData::Empty {
                message: if page_count > 0 {
                    format!("Encrypted PDF ({page_count} pages, password required)")
                } else {
                    "Encrypted PDF (password required)".to_owned()
                },
            }),
            PdfRenderOutput::Rgba(bmp) => Some(PreviewData::Pdf {
                page: bmp.page,
                page_count: bmp.page_count,
                orig_width: bmp.orig_width,
                orig_height: bmp.orig_height,
                tex_width: bmp.tex_width,
                tex_height: bmp.tex_height,
                rgba: bmp.rgba,
                total_bytes,
            }),
        };
    }

    let png = render_pdf_page_png_fallback(path, page, max_dim)?;
    if is_cancelled(seq, latest_seq) {
        return Some(PreviewData::Cancelled);
    }
    let decoded = image::load_from_memory(&png).ok()?;
    let rgba = decoded.to_rgba8();
    let (tex_width, tex_height) = (rgba.width() as usize, rgba.height() as usize);
    Some(PreviewData::Pdf {
        page: page.max(1),
        page_count: page.max(1),
        orig_width: tex_width,
        orig_height: tex_height,
        tex_width,
        tex_height,
        rgba: rgba.into_raw(),
        total_bytes,
    })
}
