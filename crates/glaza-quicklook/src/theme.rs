//! Visual theme tokens, typography helpers, syntax highlight jobs, and hex dump widgets.

use egui::{
    self, Color32, CornerRadius, FontFamily, FontId, Frame, Margin, RichText, ScrollArea, Stroke,
    TextFormat, Ui, text::LayoutJob,
};
use glaza_platform::{read_validated_font_bytes, resolve_and_validate_font};
use glaza_preview::{TokenKind, highlight_line};
use glaza_theme::{GlazaTheme, RgbaColor, SyntaxPalette};
use std::{env, path::PathBuf, sync::Arc};

/// Syntax highlighting color tokens converted for `egui`.
#[derive(Debug, Clone, Copy)]
pub struct QuickLookSyntaxPalette {
    pub normal: Color32,
    pub keyword: Color32,
    pub string: Color32,
    pub number: Color32,
    pub comment: Color32,
    pub key: Color32,
    pub ty: Color32,
}

impl From<&SyntaxPalette> for QuickLookSyntaxPalette {
    fn from(s: &SyntaxPalette) -> Self {
        Self {
            normal: to_color32(s.normal),
            keyword: to_color32(s.keyword),
            string: to_color32(s.string),
            number: to_color32(s.number),
            comment: to_color32(s.comment),
            key: to_color32(s.key),
            ty: to_color32(s.ty),
        }
    }
}

/// Self-contained color palette for rendering Quick Look independently of the host shell.
#[derive(Debug, Clone)]
pub struct QuickLookPalette {
    pub is_light: bool,
    pub bg: Color32,
    pub panel_bg: Color32,
    pub elevated_bg: Color32,
    pub border: Color32,
    pub border_strong: Color32,
    pub text: Color32,
    pub text_bright: Color32,
    pub text_dim: Color32,
    pub text_muted: Color32,
    pub accent: Color32,
    pub accent_ink: Color32,
    pub blue: Color32,
    pub cyan: Color32,
    pub green: Color32,
    pub amber: Color32,
    pub red: Color32,
    pub syntax: QuickLookSyntaxPalette,
}

impl From<&GlazaTheme> for QuickLookPalette {
    fn from(t: &GlazaTheme) -> Self {
        Self {
            is_light: t.is_light,
            bg: to_color32(t.bg),
            panel_bg: to_color32(t.panel_bg),
            elevated_bg: to_color32(t.elevated_bg),
            border: to_color32(t.border),
            border_strong: to_color32(t.border_strong),
            text: to_color32(t.text),
            text_bright: to_color32(t.text_bright),
            text_dim: to_color32(t.text_dim),
            text_muted: to_color32(t.text_muted),
            accent: to_color32(t.accent),
            accent_ink: to_color32(t.accent_ink),
            blue: to_color32(t.blue),
            cyan: to_color32(t.cyan),
            green: to_color32(t.green),
            amber: to_color32(t.amber),
            red: to_color32(t.red),
            syntax: QuickLookSyntaxPalette::from(&t.syntax),
        }
    }
}

/// Converts a platform-neutral [`RgbaColor`] into an `egui::Color32`.
pub fn to_color32(c: RgbaColor) -> Color32 {
    Color32::from_rgba_unmultiplied(c.r, c.g, c.b, c.a)
}

/// Formats byte counts into compact human-readable strings (`B`, `K`, `M`, `G`, `T`).
pub fn format_size(bytes: u64) -> String {
    if bytes < 1024 {
        return format!("{bytes}B");
    }
    let units = ["K", "M", "G", "T"];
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

/// Installs the preferred monospace font (or system default fallbacks) into `ctx`.
pub fn apply_monospace_font(ctx: &egui::Context, preferred_font: Option<&str>) -> Result<(), String> {
    if let Some(spec) = preferred_font.map(str::trim).filter(|s| !s.is_empty()) {
        let (_path, bytes) = resolve_and_validate_font(spec)?;
        install_font_bytes(ctx, bytes);
        return Ok(());
    }

    let mut defaults = Vec::new();
    if let Some(home) = env::var_os("HOME") {
        let h = PathBuf::from(home);
        defaults.push(h.join("Library/Fonts/CascadiaCode.ttf"));
        defaults.push(h.join("Library/Fonts/JetBrainsMono-Regular.ttf"));
    }
    defaults.push(PathBuf::from("/Library/Fonts/CascadiaCode.ttf"));

    for path in defaults {
        if let Ok(bytes) = read_validated_font_bytes(&path) {
            install_font_bytes(ctx, bytes);
            return Ok(());
        }
    }

    ctx.set_fonts(egui::FontDefinitions::default());
    Ok(())
}

fn install_font_bytes(ctx: &egui::Context, bytes: Vec<u8>) {
    let mut fonts = egui::FontDefinitions::default();
    fonts.font_data.insert(
        "glaza_mono".to_owned(),
        Arc::new(egui::FontData::from_owned(bytes)),
    );
    fonts
        .families
        .entry(FontFamily::Monospace)
        .or_default()
        .insert(0, "glaza_mono".to_owned());
    fonts
        .families
        .entry(FontFamily::Proportional)
        .or_default()
        .insert(0, "glaza_mono".to_owned());
    ctx.set_fonts(fonts);
}

fn token_color(kind: TokenKind, palette: &QuickLookSyntaxPalette) -> Color32 {
    match kind {
        TokenKind::Normal => palette.normal,
        TokenKind::Keyword => palette.keyword,
        TokenKind::String => palette.string,
        TokenKind::Number => palette.number,
        TokenKind::Comment => palette.comment,
        TokenKind::Key => palette.key,
        TokenKind::Type => palette.ty,
    }
}

/// Converts a single source line into a syntax-highlighted [`LayoutJob`].
pub fn highlight_to_layout_job(
    line: &str,
    language: &str,
    font: &FontId,
    palette: &QuickLookSyntaxPalette,
) -> LayoutJob {
    let highlighted = highlight_line(line, language);
    let mut job = LayoutJob::default();
    let fmt = |color: Color32| TextFormat {
        font_id: font.clone(),
        color,
        ..Default::default()
    };
    if highlighted.spans.is_empty() {
        job.append(&highlighted.display_text, 0.0, fmt(palette.normal));
        return job;
    }
    for span in highlighted.spans {
        job.append(
            &highlighted.display_text[span.start..span.end],
            0.0,
            fmt(token_color(span.kind, palette)),
        );
    }
    job
}

/// Builds a syntax-colored [`LayoutJob`] whose text matches `source` byte-for-byte for editable `TextEdit`.
pub fn build_multiline_highlight_job(
    source: &str,
    language: &str,
    font: &FontId,
    palette: &QuickLookSyntaxPalette,
) -> LayoutJob {
    let mut job = LayoutJob::default();
    let fmt = |color: Color32| TextFormat {
        font_id: font.clone(),
        color,
        ..Default::default()
    };
    if source.len() > 128 * 1024 {
        job.append(source, 0.0, fmt(palette.normal));
        return job;
    }
    for raw_seg in source.split_inclusive('\n') {
        let (line_body, has_nl) = match raw_seg.strip_suffix('\n') {
            Some(body) => (body, true),
            None => (raw_seg, false),
        };
        if !line_body.is_empty() {
            let highlighted = highlight_line(line_body, language);
            if highlighted.display_text == line_body && !highlighted.spans.is_empty() {
                for span in highlighted.spans {
                    job.append(
                        &highlighted.display_text[span.start..span.end],
                        0.0,
                        fmt(token_color(span.kind, palette)),
                    );
                }
            } else {
                job.append(line_body, 0.0, fmt(palette.normal));
            }
        }
        if has_nl {
            job.append("\n", 0.0, fmt(palette.normal));
        }
    }
    job
}

/// Renders a compact pill badge.
pub fn draw_pill(ui: &mut Ui, text: &str, bg: Color32, fg: Color32) {
    Frame::new()
        .fill(bg)
        .corner_radius(CornerRadius::same(4))
        .inner_margin(Margin::symmetric(7, 2))
        .show(ui, |ui| {
            ui.label(
                RichText::new(text)
                    .monospace()
                    .size(11.0)
                    .strong()
                    .color(fg),
            );
        });
}

/// Renders a 16-column offset + hex bytes + ASCII hex dump with virtualized row scrolling.
pub fn draw_hex_dump(
    ui: &mut Ui,
    id_salt: &str,
    bytes: &[u8],
    total_bytes: u64,
    font_size: f32,
    palette: &QuickLookPalette,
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
                .color(palette.text_muted),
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
            .color(palette.amber),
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
            let muted = fmt(palette.text_muted);
            let normal = fmt(palette.text);
            let bright = fmt(palette.text_bright);
            let dim = fmt(palette.text_dim);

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

/// Returns the subtle border stroke color when drawing window frames.
pub fn panel_stroke(palette: &QuickLookPalette) -> Stroke {
    Stroke::new(1.0, palette.border)
}
