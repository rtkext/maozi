//! Core theme data structures and TOML override schema.

use crate::color::{RgbaColor, SyntaxPalette};
use serde::Deserialize;

/// Complete resolved Maozi visual theme.
#[derive(Debug, Clone)]
pub struct MaoziTheme {
    pub id: String,
    pub name: String,
    pub is_light: bool,

    // Surfaces & borders
    pub bg: RgbaColor,
    pub panel_bg: RgbaColor,
    pub toolbar_bg: RgbaColor,
    pub elevated_bg: RgbaColor,
    pub selection_bg: RgbaColor,
    pub inactive_hover_bg: RgbaColor,
    pub row_hover_bg: RgbaColor,
    pub selected_row_bg: RgbaColor,
    pub border: RgbaColor,
    pub border_strong: RgbaColor,

    // Ink & accent
    pub text: RgbaColor,
    pub text_bright: RgbaColor,
    pub text_dim: RgbaColor,
    pub text_muted: RgbaColor,
    pub accent: RgbaColor,
    pub accent_ink: RgbaColor,

    // Semantic & file list tokens
    pub blue: RgbaColor,
    pub cyan: RgbaColor,
    pub green: RgbaColor,
    pub amber: RgbaColor,
    pub purple: RgbaColor,
    pub red: RgbaColor,
    pub image_fg: RgbaColor,

    // Component tokens (Yazi theme/flavor aligned)
    pub tab_active_bg: RgbaColor,
    pub tab_active_fg: RgbaColor,
    pub tab_inactive_fg: RgbaColor,
    pub mode_normal_bg: RgbaColor,
    pub mode_normal_fg: RgbaColor,
    pub mode_select_bg: RgbaColor,
    pub mode_select_fg: RgbaColor,
    pub mode_unset_bg: RgbaColor,
    pub mode_unset_fg: RgbaColor,
    pub which_bg: RgbaColor,
    pub which_cand: RgbaColor,
    pub which_desc: RgbaColor,
    pub which_rest: RgbaColor,

    // Typography & spacing
    pub font_family: Option<String>,
    pub mono_size: f32,
    pub body_size: f32,
    pub row_height: f32,

    pub syntax: SyntaxPalette,
}

/// Selectable theme entry exposed to theme pickers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ThemeOption {
    pub id: String,
    pub label: String,
}

/// User overrides loaded from `~/.config/maozi/theme.toml`.
#[derive(Debug, Default, Deserialize)]
pub struct MaoziThemeOverrideToml {
    pub bg: Option<String>,
    pub panel_bg: Option<String>,
    pub toolbar_bg: Option<String>,
    pub elevated_bg: Option<String>,
    pub selection_bg: Option<String>,
    pub border: Option<String>,
    pub border_strong: Option<String>,
    pub text: Option<String>,
    pub text_bright: Option<String>,
    pub text_dim: Option<String>,
    pub text_muted: Option<String>,
    pub accent: Option<String>,
    pub dir_fg: Option<String>,
    pub exec_fg: Option<String>,
    pub link_fg: Option<String>,
    pub image_fg: Option<String>,
    pub archive_fg: Option<String>,
    pub font_family: Option<String>,
    pub mono_size: Option<f32>,
    pub body_size: Option<f32>,
    pub row_height: Option<f32>,
}
