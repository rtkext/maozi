use crate::ui::{format::format_size, theme_bridge::UiTheme};
use eframe::egui::{
    self, Color32, CornerRadius, FontId, Frame, Margin, Pos2, Rect, RichText, ScrollArea, Stroke,
    TextFormat, Ui, Vec2, text::LayoutJob,
};
use std::path::Path;

pub(crate) fn draw_pill(ui: &mut Ui, text: &str, bg: Color32, fg: Color32) {
    Frame::new()
        .fill(bg)
        .corner_radius(CornerRadius::same(9))
        .inner_margin(Margin::symmetric(7, 1))
        .show(ui, |ui| {
            ui.label(RichText::new(text).monospace().size(11.0).strong().color(fg));
        });
}

pub(crate) fn paint_entry_icon(
    painter: &egui::Painter,
    center: Pos2,
    is_dir: bool,
    is_link: bool,
    name: &str,
    color: Color32,
    t: &UiTheme,
) {
    if is_dir {
        let r = Rect::from_center_size(center, Vec2::new(11.0, 8.5));
        painter.rect_filled(r, 1.5, if is_link { t.cyan } else { t.blue });
        let tab = Rect::from_min_size(Pos2::new(r.left(), r.top() - 2.0), Vec2::new(5.0, 2.5));
        painter.rect_filled(tab, 1.0, if is_link { t.cyan } else { t.blue });
        return;
    }
    let ext = Path::new(name)
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase)
        .unwrap_or_default();
    let accent = if is_link {
        t.cyan
    } else if matches!(ext.as_str(), "json" | "jsonc" | "toml" | "yaml" | "yml" | "rs") {
        t.amber
    } else if matches!(
        ext.as_str(),
        "png"
            | "jpg"
            | "jpeg"
            | "gif"
            | "webp"
            | "bmp"
            | "ico"
            | "heic"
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
            | "svg"
            | "svgz"
    ) {
        t.image_fg
    } else if matches!(
        ext.as_str(),
        "zip" | "tar" | "gz" | "tgz" | "bz2" | "xz" | "7z" | "dmg" | "iso" | "img" | "pdf"
    ) {
        t.red
    } else if matches!(
        ext.as_str(),
        "doc"
            | "docx"
            | "rtf"
            | "odt"
            | "xls"
            | "xlsx"
            | "ods"
            | "ppt"
            | "pptx"
            | "odp"
            | "pages"
            | "numbers"
            | "key"
    ) {
        t.cyan
    } else if matches!(
        ext.as_str(),
        "mp4"
            | "m4v"
            | "mov"
            | "mkv"
            | "webm"
            | "avi"
            | "flv"
            | "wmv"
            | "mts"
            | "m2ts"
            | "3gp"
            | "ogv"
            | "mpg"
            | "mpeg"
            | "mp3"
            | "wav"
            | "flac"
    ) {
        t.purple
    } else {
        color
    };
    let doc = Rect::from_center_size(center, Vec2::new(9.0, 11.5));
    painter.rect_stroke(doc, 1.5, Stroke::new(1.2, accent), egui::StrokeKind::Inside);
}

pub(crate) fn paint_gear_icon(
    painter: &egui::Painter,
    center: Pos2,
    radius: f32,
    color: Color32,
) {
    let tooth_r = radius;
    let body_r = radius * 0.70;
    let hole_r = radius * 0.30;
    painter.circle_stroke(center, body_r, Stroke::new(1.5, color));
    painter.circle_stroke(center, hole_r, Stroke::new(1.2, color));
    for i in 0..8 {
        let angle = (i as f32) * std::f32::consts::FRAC_PI_4;
        let dir = Vec2::new(angle.cos(), angle.sin());
        let p0 = center + dir * (body_r * 0.85);
        let p1 = center + dir * tooth_r;
        painter.line_segment([p0, p1], Stroke::new(1.7, color));
    }
}

pub(crate) fn meta_row(ui: &mut Ui, label_w: f32, label: &str, value: &str, t: &UiTheme) {
    ui.allocate_ui_with_layout(
        Vec2::new(label_w, 16.0),
        egui::Layout::left_to_right(egui::Align::Center),
        |ui| {
            ui.add(
                egui::Label::new(
                    RichText::new(label)
                        .monospace()
                        .size(11.0)
                        .color(t.text_muted),
                )
                .truncate(),
            );
        },
    );
    ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
        ui.add(
            egui::Label::new(RichText::new(value).monospace().size(11.5).color(t.text_dim))
                .truncate(),
        );
    });
    ui.end_row();
}

/// Resolves a semantic color token or `#RRGGBB` string emitted by `_G.glaza` Lua hooks.
pub(crate) fn resolve_lua_color(token: Option<&str>, t: &UiTheme) -> Color32 {
    let raw = token.map(str::trim).unwrap_or("");
    if let Some(hex) = raw.strip_prefix('#')
        && hex.len() == 6
        && let (Ok(r), Ok(g), Ok(b)) = (
            u8::from_str_radix(&hex[0..2], 16),
            u8::from_str_radix(&hex[2..4], 16),
            u8::from_str_radix(&hex[4..6], 16),
        )
    {
        return Color32::from_rgb(r, g, b);
    }
    match raw.to_ascii_lowercase().as_str() {
        "green" => t.green,
        "yellow" | "amber" => t.amber,
        "red" | "error" => t.red,
        "cyan" => t.cyan,
        "blue" => t.blue,
        "purple" | "magenta" => t.purple,
        "dim" | "muted" => t.text_dim,
        "bright" | "white" => t.text_bright,
        _ => t.accent,
    }
}

/// Renders a virtual-scrolled 16-column `offset | hex | ascii` dump like macOS hex viewers.
pub(crate) fn draw_hex_dump(
    ui: &mut Ui,
    id_salt: &str,
    bytes: &[u8],
    total_bytes: u64,
    font_size: f32,
    t: &UiTheme,
) {
    if bytes.is_empty() {
        ui.centered_and_justified(|ui| {
            ui.label(
                RichText::new(if total_bytes == 0 {
                    "Empty binary file (0 B)"
                } else {
                    "Binary preview unavailable"
                })
                .monospace()
                .color(t.text_muted),
            );
        });
        return;
    }

    if (bytes.len() as u64) < total_bytes {
        ui.label(
            RichText::new(format!(
                "Showing first {} of {} ({} bytes)",
                format_size(bytes.len() as u64),
                format_size(total_bytes),
                total_bytes
            ))
            .monospace()
            .size(11.0)
            .color(t.amber),
        );
        ui.add_space(3.0);
    }

    let font = FontId::monospace(font_size);
    let row_h = (font_size + 5.0).max(16.0);
    let row_count = bytes.len().div_ceil(16);

    ScrollArea::both()
        .id_salt(id_salt)
        .auto_shrink([false, false])
        .show_rows(ui, row_h, row_count, |ui, range| {
            let fmt = |color: Color32| TextFormat {
                font_id: font.clone(),
                color,
                ..Default::default()
            };
            let muted = fmt(t.text_muted);
            let normal = fmt(t.text);
            let bright = fmt(t.text_bright);
            let dim = fmt(t.text_dim);

            for row_idx in range {
                let start = row_idx * 16;
                let chunk = &bytes[start..(start + 16).min(bytes.len())];
                let mut job = LayoutJob::default();
                job.append(&format!("{start:08x}   "), 0.0, muted.clone());

                for col in 0..16 {
                    if let Some(&b) = chunk.get(col) {
                        let byte_fmt = if b == 0 {
                            muted.clone()
                        } else if (0x20..=0x7e).contains(&b) {
                            bright.clone()
                        } else {
                            normal.clone()
                        };
                        job.append(&format!("{b:02x}"), 0.0, byte_fmt);
                    } else {
                        job.append("  ", 0.0, muted.clone());
                    }
                    if col + 1 < 16 {
                        job.append(" ", 0.0, muted.clone());
                    }
                }

                job.append("   ", 0.0, muted.clone());
                let ascii: String = chunk
                    .iter()
                    .map(|&b| if (0x20..=0x7e).contains(&b) { b as char } else { '.' })
                    .collect();
                job.append(&ascii, 0.0, dim.clone());

                ui.horizontal(|ui| {
                    ui.add_space(6.0);
                    ui.add(egui::Label::new(job).selectable(true));
                });
            }
        });
}
