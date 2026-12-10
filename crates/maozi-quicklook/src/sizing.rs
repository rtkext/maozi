//! Monitor- and DPI-aware OS viewport sizing for Quick Look content ("true scale").

use egui::Vec2;
use maozi_preview::PreviewData;

pub const MIN_VIEWPORT_SIZE: Vec2 = Vec2::new(560.0, 380.0);
const HEADER_ALLOWANCE_H: f32 = 52.0;
const VIDEO_ALLOWANCE_H: f32 = 100.0;
const IMAGE_PADDING_W: f32 = 16.0;
const PDF_PADDING: Vec2 = Vec2::new(16.0, 56.0);

/// Computes the natural Quick Look OS window size for `data` constrained by `monitor_size`.
///
/// Images and video open at 1:1 point dimensions when they fit within 84% of the monitor
/// (preserving Retina 2x pixel sharpness via `MAX_QUICKLOOK_IMAGE_DIM`), while PDFs expand
/// to fit a readable full page height without cramming inside a small fixed modal box.
pub fn compute_target_viewport_size(
    data: &PreviewData,
    monitor_size: Option<Vec2>,
    _pixels_per_point: f32,
) -> Vec2 {
    let mon = monitor_size.unwrap_or(Vec2::new(1440.0, 900.0));
    let max_w = (mon.x * 0.84).max(MIN_VIEWPORT_SIZE.x);
    let max_h = (mon.y * 0.84).max(MIN_VIEWPORT_SIZE.y);

    match data {
        PreviewData::Image {
            orig_width,
            orig_height,
            ..
        }
        | PreviewData::Video {
            orig_width,
            orig_height,
            ..
        } if *orig_width > 0 && *orig_height > 0 => {
            let chrome_h = if matches!(data, PreviewData::Video { .. }) {
                VIDEO_ALLOWANCE_H
            } else {
                HEADER_ALLOWANCE_H
            };
            let iw = *orig_width as f32;
            let ih = *orig_height as f32;
            let avail_w = (max_w - IMAGE_PADDING_W).max(200.0);
            let avail_h = (max_h - chrome_h).max(200.0);
            let scale = (avail_w / iw).min(avail_h / ih).min(1.0);
            let w = (iw * scale + IMAGE_PADDING_W).clamp(MIN_VIEWPORT_SIZE.x, max_w);
            let h = (ih * scale + chrome_h).clamp(MIN_VIEWPORT_SIZE.y, max_h);
            Vec2::new(w.round(), h.round())
        }
        PreviewData::Pdf {
            orig_width,
            orig_height,
            page_sizes,
            ..
        } => {
            let (pw, ph) = page_sizes
                .first()
                .map(|&(w, h)| (w as f32, h as f32))
                .unwrap_or((*orig_width as f32, *orig_height as f32));
            if pw > 0.0 && ph > 0.0 {
                let avail_w = (max_w - PDF_PADDING.x).max(320.0);
                let avail_h = (max_h - PDF_PADDING.y).max(460.0);
                let scale = (avail_h / ph).min(avail_w / pw).clamp(0.85, 2.0);
                let w = (pw * scale + PDF_PADDING.x).clamp(720.0_f32.min(max_w), max_w);
                let h = (ph * scale + PDF_PADDING.y).clamp(560.0, max_h);
                Vec2::new(w.round(), h.round())
            } else {
                Vec2::new((mon.x * 0.62).clamp(680.0, max_w), (mon.y * 0.82).clamp(620.0, max_h))
            }
        }
        PreviewData::Text { .. }
        | PreviewData::Document { .. }
        | PreviewData::Binary { .. }
        | PreviewData::Archive { .. }
        | PreviewData::Directory { .. }
        | PreviewData::Plugin { .. } => Vec2::new(
            (mon.x * 0.66).clamp(760.0, 1180.0).min(max_w).round(),
            (mon.y * 0.74).clamp(540.0, 900.0).min(max_h).round(),
        ),
        PreviewData::Image { .. }
        | PreviewData::Video { .. }
        | PreviewData::Empty { .. }
        | PreviewData::Cancelled => {
            Vec2::new(760.0_f32.min(max_w).round(), 520.0_f32.min(max_h).round())
        }
    }
}
