use eframe::egui::{self, Color32, FontFamily, FontId, Stroke};
pub(crate) use maozi_quicklook::{
    QuickLookPalette, QuickLookSyntaxPalette as UiSyntaxPalette,
    apply_monospace_font as try_apply_font, highlight_to_layout_job, to_color32,
};
use maozi_theme::{MaoziTheme, blend_color};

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

impl From<&MaoziTheme> for UiTheme {
    fn from(t: &MaoziTheme) -> Self {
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

impl UiTheme {
    pub(crate) fn to_ql_palette(&self) -> QuickLookPalette {
        QuickLookPalette {
            is_light: self.is_light,
            bg: self.bg,
            panel_bg: self.panel_bg,
            elevated_bg: self.elevated_bg,
            border: self.border,
            border_strong: self.border_strong,
            text: self.text,
            text_bright: self.text_bright,
            text_dim: self.text_dim,
            text_muted: self.text_muted,
            accent: self.accent,
            accent_ink: self.accent_ink,
            blue: self.blue,
            cyan: self.cyan,
            green: self.green,
            amber: self.amber,
            red: self.red,
            syntax: self.syntax,
        }
    }
}

pub(crate) fn apply_to_egui(theme: &MaoziTheme, ctx: &egui::Context, reload_font: bool) {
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
