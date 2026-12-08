//! Native PDF page rasterizer preview handler (CoreGraphics on macOS, `pdftoppm` fallback).

use crate::{loader::is_cancelled, model::PreviewData};
use glaza_platform::{
    PdfDocInfo, PdfRenderOutput, read_pdf_doc_info, render_pdf_bytes_png_fallback,
    render_pdf_page_png_fallback, render_pdf_page_rgba, render_pdf_page_rgba_from_bytes,
};
use std::{
    path::Path,
    sync::{Arc, atomic::AtomicU64},
};

fn decode_png_fallback_preview(
    png: &[u8],
    page: usize,
    doc_info: Option<PdfDocInfo>,
    total_bytes: u64,
    source_pdf_bytes: Option<Arc<Vec<u8>>>,
) -> Option<PreviewData> {
    if let Some(info) = &doc_info
        && info.encrypted
    {
        return Some(PreviewData::Empty {
            message: if info.page_count > 0 {
                format!("Encrypted PDF ({} pages, password required)", info.page_count)
            } else {
                "Encrypted PDF (password required)".to_owned()
            },
        });
    }
    let decoded = image::load_from_memory(png).ok()?;
    let rgba = decoded.to_rgba8();
    let (tex_width, tex_height) = (rgba.width() as usize, rgba.height() as usize);
    let page_clamped = page.max(1);
    let (orig_width, orig_height, page_count, page_sizes) = if let Some(info) = doc_info {
        let count = info.page_count.max(page_clamped);
        let sizes = if info.page_sizes.is_empty() {
            vec![(
                tex_width.min(65000) as u16,
                tex_height.min(65000) as u16,
            )]
        } else {
            info.page_sizes
        };
        let (ow, oh) = sizes
            .get(page_clamped.saturating_sub(1))
            .copied()
            .map(|(w, h)| (usize::from(w), usize::from(h)))
            .unwrap_or((tex_width, tex_height));
        (ow, oh, count, sizes)
    } else {
        (
            tex_width,
            tex_height,
            page_clamped,
            vec![(
                tex_width.min(65000) as u16,
                tex_height.min(65000) as u16,
            )],
        )
    };
    Some(PreviewData::Pdf {
        page: page_clamped,
        page_count,
        orig_width,
        orig_height,
        tex_width,
        tex_height,
        page_sizes,
        source_pdf_bytes,
        rgba: rgba.into_raw(),
        total_bytes,
    })
}

/// Renders `page` (1-based) of an on-disk PDF file into `PreviewData::Pdf`.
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
        return Some(convert_render_output(output, total_bytes, None));
    }

    let doc_info = read_pdf_doc_info(path);
    if let Some(info) = &doc_info
        && info.encrypted
    {
        return decode_png_fallback_preview(&[], page, doc_info, total_bytes, None);
    }
    let png = render_pdf_page_png_fallback(path, page, max_dim)?;
    if is_cancelled(seq, latest_seq) {
        return Some(PreviewData::Cancelled);
    }
    decode_png_fallback_preview(&png, page, doc_info, total_bytes, None)
}

/// Renders `page` (1-based) of an in-memory PDF byte buffer (e.g. paginated Office doc).
pub fn read_pdf_bytes_preview(
    pdf_bytes: Arc<Vec<u8>>,
    page: usize,
    total_bytes: u64,
    seq: u64,
    latest_seq: Option<&AtomicU64>,
    max_dim: u32,
) -> Option<PreviewData> {
    if is_cancelled(seq, latest_seq) {
        return Some(PreviewData::Cancelled);
    }
    if let Some(output) = render_pdf_page_rgba_from_bytes(&pdf_bytes, page, max_dim) {
        if is_cancelled(seq, latest_seq) {
            return Some(PreviewData::Cancelled);
        }
        return Some(convert_render_output(output, total_bytes, Some(pdf_bytes)));
    }

    let (png, doc_info) = render_pdf_bytes_png_fallback(&pdf_bytes, page, max_dim)?;
    if is_cancelled(seq, latest_seq) {
        return Some(PreviewData::Cancelled);
    }
    decode_png_fallback_preview(&png, page, doc_info, total_bytes, Some(pdf_bytes))
}

fn convert_render_output(
    output: PdfRenderOutput,
    total_bytes: u64,
    source_pdf_bytes: Option<Arc<Vec<u8>>>,
) -> PreviewData {
    match output {
        PdfRenderOutput::Encrypted { page_count } => PreviewData::Empty {
            message: if page_count > 0 {
                format!("Encrypted PDF ({page_count} pages, password required)")
            } else {
                "Encrypted PDF (password required)".to_owned()
            },
        },
        PdfRenderOutput::Rgba(bmp) => PreviewData::Pdf {
            page: bmp.page,
            page_count: bmp.page_count,
            orig_width: bmp.orig_width,
            orig_height: bmp.orig_height,
            tex_width: bmp.tex_width,
            tex_height: bmp.tex_height,
            page_sizes: bmp.page_sizes,
            source_pdf_bytes,
            rgba: bmp.rgba,
            total_bytes,
        },
    }
}
