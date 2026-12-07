use eframe::egui::{
    self, Color32, FontFamily, FontId, Stroke, TextFormat, text::LayoutJob,
};
use glaza_platform::{read_validated_font_bytes, resolve_and_validate_font};
use glaza_preview::{TokenKind, highlight_line};
use glaza_theme::{GlazaTheme, RgbaColor, SyntaxPalette, blend_color};
use std::{env, path::PathBuf, sync::Arc};

#[derive(Debug, Clone, Copy)]
pub(crate) struct UiSyntaxPalette {
    pub normal: Color32,
    pub keyword: Color32,
    pub string: Color32,
    pub number: Color32,
    pub comment: Color32,
    pub key: Color32,
    pub ty: Color32,
}

impl From<&SyntaxPalette> for UiSyntaxPalette {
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

#[derive(Debug, Clone)]
pub(crate) struct UiTheme {
    pub name: String,
    pub is_light: bool,

    pub bg: Color32,
    pub panel_bg: Color32,
    pub toolbar_bg: Color32,
    pub elevated_bg: Color32,
    pub selection_bg: Color32,
    pub inactive_hover_bg: Color32,
    pub row_hover_bg: Color32,
    pub selected_row_bg: Color32,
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
    pub purple: Color32,
    pub red: Color32,
    pub image_fg: Color32,

    pub tab_active_bg: Color32,
    pub tab_active_fg: Color32,
    pub tab_inactive_fg: Color32,
    pub mode_normal_bg: Color32,
    pub mode_normal_fg: Color32,
    pub mode_select_bg: Color32,
    pub mode_select_fg: Color32,
    pub mode_unset_bg: Color32,
    pub mode_unset_fg: Color32,
    pub which_bg: Color32,
    pub which_cand: Color32,
    pub which_desc: Color32,
    pub which_rest: Color32,

    pub mono_size: f32,
    pub row_height: f32,

    pub syntax: UiSyntaxPalette,
}

impl From<&GlazaTheme> for UiTheme {
    fn from(t: &GlazaTheme) -> Self {
        Self {
            name: t.name.clone(),
            is_light: t.is_light,
            bg: to_color32(t.bg),
            panel_bg: to_color32(t.panel_bg),
            toolbar_bg: to_color32(t.toolbar_bg),
            elevated_bg: to_color32(t.elevated_bg),
            selection_bg: to_color32(t.selection_bg),
            inactive_hover_bg: to_color32(t.inactive_hover_bg),
            row_hover_bg: to_color32(t.row_hover_bg),
            selected_row_bg: to_color32(t.selected_row_bg),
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
            purple: to_color32(t.purple),
            red: to_color32(t.red),
            image_fg: to_color32(t.image_fg),
            tab_active_bg: to_color32(t.tab_active_bg),
            tab_active_fg: to_color32(t.tab_active_fg),
            tab_inactive_fg: to_color32(t.tab_inactive_fg),
            mode_normal_bg: to_color32(t.mode_normal_bg),
            mode_normal_fg: to_color32(t.mode_normal_fg),
            mode_select_bg: to_color32(t.mode_select_bg),
            mode_select_fg: to_color32(t.mode_select_fg),
            mode_unset_bg: to_color32(t.mode_unset_bg),
            mode_unset_fg: to_color32(t.mode_unset_fg),
            which_bg: to_color32(t.which_bg),
            which_cand: to_color32(t.which_cand),
            which_desc: to_color32(t.which_desc),
            which_rest: to_color32(t.which_rest),
            mono_size: t.mono_size,
            row_height: t.row_height,
            syntax: UiSyntaxPalette::from(&t.syntax),
        }
    }
}

pub(crate) fn to_color32(c: RgbaColor) -> Color32 {
    Color32::from_rgba_unmultiplied(c.r, c.g, c.b, c.a)
}

pub(crate) fn apply_to_egui(theme: &GlazaTheme, ctx: &egui::Context, reload_font: bool) {
    if reload_font && try_apply_font(ctx, theme.font_family.as_deref()).is_err() {
        let _ = try_apply_font(ctx, None);
    }
    let base_theme = if theme.is_light {
        egui::Theme::Light
    } else {
        egui::Theme::Dark
    };
    ctx.set_theme(base_theme);

    let ui_theme = UiTheme::from(theme);
    let mut visuals = if theme.is_light {
        egui::Visuals::light()
    } else {
        egui::Visuals::dark()
    };
    visuals.window_fill = ui_theme.elevated_bg;
    visuals.panel_fill = ui_theme.panel_bg;
    visuals.extreme_bg_color = ui_theme.bg;
    visuals.faint_bg_color = ui_theme.toolbar_bg;
    visuals.selection.bg_fill = ui_theme.selection_bg;
    visuals.selection.stroke = Stroke::new(1.0, ui_theme.accent);
    visuals.widgets.noninteractive.bg_fill = ui_theme.panel_bg;
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0, ui_theme.text);
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, ui_theme.border);
    visuals.widgets.inactive.bg_fill = ui_theme.elevated_bg;
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0, ui_theme.text);
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0, ui_theme.border);
    visuals.widgets.hovered.bg_fill = to_color32(blend_color(theme.elevated_bg, theme.accent, 0.14));
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0, ui_theme.border_strong);
    visuals.widgets.active.bg_fill = ui_theme.selection_bg;
    visuals.widgets.active.fg_stroke = Stroke::new(1.0, ui_theme.text_bright);
    ctx.set_visuals_of(base_theme, visuals);

    let mut style = (*ctx.style_of(base_theme)).clone();
    style
        .text_styles
        .insert(egui::TextStyle::Body, FontId::new(theme.body_size, FontFamily::Proportional));
    style
        .text_styles
        .insert(egui::TextStyle::Monospace, FontId::new(theme.mono_size, FontFamily::Monospace));
    style.spacing.scroll = egui::style::ScrollStyle {
        bar_width: 5.0,
        ..Default::default()
    };
    ctx.set_style_of(base_theme, style);
}

/// Validates and loads `preferred_font` into `ctx`, or resets to the bundled/default font when `None`.
pub(crate) fn try_apply_font(
    ctx: &egui::Context,
    preferred_font: Option<&str>,
) -> Result<(), String> {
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

fn token_color(kind: TokenKind, palette: &UiSyntaxPalette) -> Color32 {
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

pub(crate) fn highlight_to_layout_job(
    line: &str,
    language: &str,
    font: &FontId,
    palette: &UiSyntaxPalette,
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
pub(crate) fn build_multiline_highlight_job(
    source: &str,
    language: &str,
    font: &FontId,
    palette: &UiSyntaxPalette,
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

#[cfg(test)]
mod tests {
    use super::{UiTheme, build_multiline_highlight_job};
    use eframe::egui::FontId;
    use glaza_theme::GlazaTheme;

    #[test]
    fn multiline_highlight_job_preserves_exact_source_bytes() {
        let theme = UiTheme::from(&GlazaTheme::kaku_oled());
        let font = FontId::monospace(12.5);
        let long_line = "x".repeat(4500);
        let sample = format!(
            "# comment line\nexport CLOUD_CODE_URL=\"https://example.com\"\n\n\tindented = true\n{long_line}\nend"
        );
        let job = build_multiline_highlight_job(&sample, "sh", &font, &theme.syntax);
        assert_eq!(job.text, sample);
    }
}
