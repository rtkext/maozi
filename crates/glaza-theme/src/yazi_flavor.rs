//! Yazi `theme.toml` / `flavor.toml` deserialization and theme resolution.

use crate::{
    color::{RgbaColor, blend_color, color_luminance, contrast_ink, parse_yazi_color},
    model::{GlazaTheme, GlazaThemeOverrideToml, ThemeOption},
};
use serde::Deserialize;
use std::{fs, path::Path};

/// Raw Yazi style pair (`fg` and `bg` color strings).
#[derive(Debug, Default, Clone, Deserialize)]
pub struct RawYaziStyle {
    pub fg: Option<String>,
    pub bg: Option<String>,
}

impl RawYaziStyle {
    /// Parses the optional foreground color.
    pub fn fg_color(&self) -> Option<RgbaColor> {
        self.fg.as_deref().and_then(parse_yazi_color)
    }

    /// Parses the optional background color.
    pub fn bg_color(&self) -> Option<RgbaColor> {
        self.bg.as_deref().and_then(parse_yazi_color)
    }
}

/// `[flavor]` section referencing dark/light Yazi flavor names.
#[derive(Debug, Default, Deserialize)]
pub struct RawFlavorRef {
    pub dark: Option<String>,
    pub light: Option<String>,
}

/// `[mgr]` section of a Yazi theme or flavor TOML file.
#[derive(Debug, Default, Deserialize)]
pub struct RawMgrTheme {
    pub cwd: Option<RawYaziStyle>,
    pub symlink_target: Option<RawYaziStyle>,
    pub marker_copied: Option<RawYaziStyle>,
    pub marker_cut: Option<RawYaziStyle>,
    pub marker_selected: Option<RawYaziStyle>,
    pub border_style: Option<RawYaziStyle>,
}

/// `[tabs]` section of a Yazi theme or flavor TOML file.
#[derive(Debug, Default, Deserialize)]
pub struct RawTabsTheme {
    pub active: Option<RawYaziStyle>,
    pub inactive: Option<RawYaziStyle>,
}

/// `[mode]` section of a Yazi theme or flavor TOML file.
#[derive(Debug, Default, Deserialize)]
pub struct RawModeTheme {
    pub normal_main: Option<RawYaziStyle>,
    pub normal_alt: Option<RawYaziStyle>,
    pub select_main: Option<RawYaziStyle>,
    pub unset_main: Option<RawYaziStyle>,
}

/// `[indicator]` section of a Yazi theme or flavor TOML file.
#[derive(Debug, Default, Deserialize)]
pub struct RawIndicatorTheme {
    pub parent: Option<RawYaziStyle>,
    pub current: Option<RawYaziStyle>,
}

/// `[which]` section of a Yazi theme or flavor TOML file.
#[derive(Debug, Default, Deserialize)]
pub struct RawWhichTheme {
    pub mask: Option<RawYaziStyle>,
    pub cand: Option<RawYaziStyle>,
    pub rest: Option<RawYaziStyle>,
    pub desc: Option<RawYaziStyle>,
}

/// `[notify]` section of a Yazi theme or flavor TOML file.
#[derive(Debug, Default, Deserialize)]
pub struct RawNotifyTheme {
    pub title_info: Option<RawYaziStyle>,
    pub title_error: Option<RawYaziStyle>,
}

/// Single rule entry in `[filetype].rules`.
#[derive(Debug, Default, Deserialize)]
pub struct RawFiletypeRule {
    pub url: Option<String>,
    pub mime: Option<String>,
    pub is: Option<String>,
    pub fg: Option<String>,
}

/// `[filetype]` section of a Yazi theme or flavor TOML file.
#[derive(Debug, Default, Deserialize)]
pub struct RawFiletypeTheme {
    #[serde(default)]
    pub rules: Vec<RawFiletypeRule>,
}

/// Deserialized representation of a Yazi `theme.toml` or `flavor.toml`.
#[derive(Debug, Default, Deserialize)]
pub struct RawYaziThemeToml {
    #[serde(default)]
    pub flavor: RawFlavorRef,
    #[serde(default)]
    pub mgr: RawMgrTheme,
    #[serde(default)]
    pub tabs: RawTabsTheme,
    #[serde(default)]
    pub mode: RawModeTheme,
    #[serde(default)]
    pub indicator: RawIndicatorTheme,
    #[serde(default)]
    pub which: RawWhichTheme,
    #[serde(default)]
    pub notify: RawNotifyTheme,
    #[serde(default)]
    pub filetype: RawFiletypeTheme,
}

impl RawYaziThemeToml {
    /// Overlays defined fields from `other` onto `self`.
    pub fn merge_from(&mut self, other: Self) {
        macro_rules! opt_merge {
            ($dst:expr, $src:expr) => {
                if $src.is_some() {
                    $dst = $src;
                }
            };
        }
        opt_merge!(self.mgr.cwd, other.mgr.cwd);
        opt_merge!(self.mgr.symlink_target, other.mgr.symlink_target);
        opt_merge!(self.mgr.marker_copied, other.mgr.marker_copied);
        opt_merge!(self.mgr.marker_cut, other.mgr.marker_cut);
        opt_merge!(self.mgr.marker_selected, other.mgr.marker_selected);
        opt_merge!(self.mgr.border_style, other.mgr.border_style);
        opt_merge!(self.tabs.active, other.tabs.active);
        opt_merge!(self.tabs.inactive, other.tabs.inactive);
        opt_merge!(self.mode.normal_main, other.mode.normal_main);
        opt_merge!(self.mode.normal_alt, other.mode.normal_alt);
        opt_merge!(self.mode.select_main, other.mode.select_main);
        opt_merge!(self.mode.unset_main, other.mode.unset_main);
        opt_merge!(self.indicator.parent, other.indicator.parent);
        opt_merge!(self.indicator.current, other.indicator.current);
        opt_merge!(self.which.mask, other.which.mask);
        opt_merge!(self.which.cand, other.which.cand);
        opt_merge!(self.which.rest, other.which.rest);
        opt_merge!(self.which.desc, other.which.desc);
        opt_merge!(self.notify.title_info, other.notify.title_info);
        opt_merge!(self.notify.title_error, other.notify.title_error);
        if !other.filetype.rules.is_empty() {
            self.filetype.rules = other.filetype.rules;
        }
    }
}

impl GlazaTheme {
    /// Builds a [`GlazaTheme`] from a parsed Yazi `theme.toml` / `flavor.toml`.
    pub fn from_yazi_raw(id: String, name: String, raw: &RawYaziThemeToml) -> Self {
        let inferred_surface = raw
            .which
            .mask
            .as_ref()
            .and_then(|s| s.bg_color())
            .or_else(|| raw.indicator.parent.as_ref().and_then(|s| s.bg_color()))
            .or_else(|| raw.tabs.inactive.as_ref().and_then(|s| s.bg_color()))
            .or_else(|| raw.mode.normal_main.as_ref().and_then(|s| s.fg_color()));

        let is_light = inferred_surface
            .map(|c| color_luminance(c) > 0.52)
            .unwrap_or(false);

        let mut theme = if is_light {
            Self::kaku_light()
        } else {
            Self::kaku_oled()
        };
        theme.id = id;
        theme.name = name;

        let dark_surface = raw
            .which
            .mask
            .as_ref()
            .and_then(|s| s.bg_color())
            .or_else(|| raw.indicator.parent.as_ref().and_then(|s| s.bg_color()));
        let secondary_surface = raw
            .tabs
            .inactive
            .as_ref()
            .and_then(|s| s.bg_color())
            .or_else(|| raw.mode.normal_alt.as_ref().and_then(|s| s.bg_color()));

        if let Some(bg) = raw
            .mode
            .normal_main
            .as_ref()
            .and_then(|s| s.fg_color())
            .filter(|&c| {
                if is_light {
                    color_luminance(c) > 0.72
                } else {
                    color_luminance(c) < 0.25
                }
            })
        {
            theme.bg = bg;
            theme.panel_bg = bg;
        } else if let Some(s) = dark_surface {
            theme.bg = if is_light { s } else { blend_color(s, RgbaColor::BLACK, 0.45) };
            theme.panel_bg = theme.bg;
        }

        if let Some(s) = dark_surface {
            theme.toolbar_bg = blend_color(theme.bg, s, 0.6);
            theme.elevated_bg = s;
            theme.which_bg = s;
        }
        if let Some(s) = secondary_surface {
            theme.selection_bg = blend_color(theme.bg, s, 0.85);
            theme.inactive_hover_bg = blend_color(theme.bg, s, 0.55);
            theme.tab_active_bg = s;
        }
        if let Some(b) = raw.mgr.border_style.as_ref().and_then(|s| s.fg_color()) {
            theme.border = blend_color(theme.bg, b, 0.55);
            theme.border_strong = b;
        }

        if let Some(accent) = raw
            .tabs
            .active
            .as_ref()
            .and_then(|s| s.bg_color())
            .or_else(|| raw.mode.normal_main.as_ref().and_then(|s| s.bg_color()))
            .or_else(|| raw.indicator.current.as_ref().and_then(|s| s.bg_color()))
        {
            theme.accent = accent;
            theme.mode_normal_bg = accent;
            theme.accent_ink = raw
                .mode
                .normal_main
                .as_ref()
                .and_then(|s| s.fg_color())
                .unwrap_or_else(|| contrast_ink(accent));
            theme.mode_normal_fg = theme.accent_ink;
            theme.selection_bg =
                blend_color(theme.elevated_bg, accent, if is_light { 0.18 } else { 0.24 });
        }

        if let Some(fg) = raw.tabs.inactive.as_ref().and_then(|s| s.fg_color()) {
            theme.text = fg;
            theme.which_desc = fg;
            theme.text_dim = blend_color(fg, theme.bg, 0.22);
            theme.syntax.normal = fg;
        }
        if let Some(fg) = raw
            .indicator
            .current
            .as_ref()
            .and_then(|s| s.fg_color())
        {
            theme.text_bright = fg;
            theme.tab_active_fg = fg;
        } else {
            theme.text_bright = theme.text;
            theme.tab_active_fg = theme.text;
        }
        if let Some(muted) = raw
            .mgr
            .symlink_target
            .as_ref()
            .and_then(|s| s.fg_color())
            .or_else(|| raw.which.rest.as_ref().and_then(|s| s.fg_color()))
        {
            theme.text_muted = muted;
            theme.tab_inactive_fg = muted;
            theme.which_rest = muted;
            theme.syntax.comment = muted;
        }

        if let Some(c) = raw.mode.select_main.as_ref().and_then(|s| s.bg_color()) {
            theme.mode_select_bg = c;
            theme.green = c;
            theme.syntax.string = c;
        }
        if let Some(c) = raw.mode.select_main.as_ref().and_then(|s| s.fg_color()) {
            theme.mode_select_fg = c;
        }
        if let Some(c) = raw.mode.unset_main.as_ref().and_then(|s| s.bg_color()) {
            theme.mode_unset_bg = c;
            theme.amber = c;
            theme.syntax.number = c;
        }
        if let Some(c) = raw.mode.unset_main.as_ref().and_then(|s| s.fg_color()) {
            theme.mode_unset_fg = c;
        }

        if let Some(c) = raw.mgr.cwd.as_ref().and_then(|s| s.fg_color()) {
            theme.cyan = c;
            theme.syntax.ty = c;
        }
        if let Some(c) = raw
            .mgr
            .marker_cut
            .as_ref()
            .and_then(|s| s.bg_color().or_else(|| s.fg_color()))
        {
            theme.red = c;
        }
        if let Some(c) = raw
            .mgr
            .marker_copied
            .as_ref()
            .and_then(|s| s.bg_color().or_else(|| s.fg_color()))
        {
            theme.green = c;
        }
        if let Some(c) = raw
            .mgr
            .marker_selected
            .as_ref()
            .and_then(|s| s.bg_color().or_else(|| s.fg_color()))
        {
            theme.amber = c;
            theme.selected_row_bg = RgbaColor::from_rgba_unmultiplied(c.r, c.g, c.b, 28);
        }

        if let Some(c) = raw.which.cand.as_ref().and_then(|s| s.fg_color()) {
            theme.which_cand = c;
        }
        if let Some(c) = raw.which.desc.as_ref().and_then(|s| s.fg_color()) {
            theme.which_desc = c;
            theme.purple = c;
            theme.syntax.keyword = c;
        }
        if let Some(c) = raw.notify.title_error.as_ref().and_then(|s| s.fg_color()) {
            theme.red = c;
        }
        if let Some(c) = raw.notify.title_info.as_ref().and_then(|s| s.fg_color()) {
            theme.green = c;
        }

        for rule in &raw.filetype.rules {
            let Some(fg) = rule.fg.as_deref().and_then(parse_yazi_color) else {
                continue;
            };
            if rule.url.as_deref() == Some("*/") && rule.is.is_none() {
                theme.blue = fg;
                theme.syntax.key = fg;
            } else if rule.is.as_deref() == Some("exec") {
                theme.green = fg;
            } else if rule.mime.as_deref() == Some("image/*") {
                theme.image_fg = fg;
            } else if rule
                .mime
                .as_deref()
                .is_some_and(|m| m.contains("zip") || m.contains("tar"))
            {
                theme.red = fg;
            }
        }

        theme
    }

    /// Applies user TOML overrides from `~/.config/glaza/theme.toml`.
    pub fn apply_custom_overrides(&mut self, ov: &GlazaThemeOverrideToml) {
        if let Some(c) = ov.bg.as_deref().and_then(parse_yazi_color) {
            self.bg = c;
        }
        if let Some(c) = ov.panel_bg.as_deref().and_then(parse_yazi_color) {
            self.panel_bg = c;
        }
        if let Some(c) = ov.toolbar_bg.as_deref().and_then(parse_yazi_color) {
            self.toolbar_bg = c;
        }
        if let Some(c) = ov.elevated_bg.as_deref().and_then(parse_yazi_color) {
            self.elevated_bg = c;
            self.which_bg = c;
        }
        if let Some(c) = ov.selection_bg.as_deref().and_then(parse_yazi_color) {
            self.selection_bg = c;
        }
        if let Some(c) = ov.border.as_deref().and_then(parse_yazi_color) {
            self.border = c;
        }
        if let Some(c) = ov.border_strong.as_deref().and_then(parse_yazi_color) {
            self.border_strong = c;
        }
        if let Some(c) = ov.text.as_deref().and_then(parse_yazi_color) {
            self.text = c;
        }
        if let Some(c) = ov.text_bright.as_deref().and_then(parse_yazi_color) {
            self.text_bright = c;
        }
        if let Some(c) = ov.text_dim.as_deref().and_then(parse_yazi_color) {
            self.text_dim = c;
        }
        if let Some(c) = ov.text_muted.as_deref().and_then(parse_yazi_color) {
            self.text_muted = c;
        }
        if let Some(c) = ov.accent.as_deref().and_then(parse_yazi_color) {
            self.accent = c;
            self.accent_ink = contrast_ink(c);
        }
        if let Some(c) = ov.dir_fg.as_deref().and_then(parse_yazi_color) {
            self.blue = c;
        }
        if let Some(c) = ov.exec_fg.as_deref().and_then(parse_yazi_color) {
            self.green = c;
        }
        if let Some(c) = ov.link_fg.as_deref().and_then(parse_yazi_color) {
            self.cyan = c;
        }
        if let Some(c) = ov.image_fg.as_deref().and_then(parse_yazi_color) {
            self.image_fg = c;
        }
        if let Some(c) = ov.archive_fg.as_deref().and_then(parse_yazi_color) {
            self.red = c;
        }
        if let Some(f) = &ov.font_family
            && !f.trim().is_empty()
        {
            self.font_family = Some(f.trim().to_owned());
        }
        if let Some(s) = ov.mono_size
            && s.is_finite()
        {
            self.mono_size = s.clamp(9.0, 22.0);
        }
        if let Some(s) = ov.body_size
            && s.is_finite()
        {
            self.body_size = s.clamp(9.0, 22.0);
        }
        if let Some(h) = ov.row_height
            && h.is_finite()
        {
            self.row_height = h.clamp(18.0, 40.0);
        }
    }

    /// Applies typography and density overrides from `[ui]` in `~/.config/glaza/config.toml`.
    pub fn apply_ui_config(&mut self, ui: &glaza_yazi_config::GlazaUiConfig) {
        if let Some(f) = &ui.font_family
            && !f.trim().is_empty()
        {
            self.font_family = Some(f.trim().to_owned());
        }
        if let Some(s) = ui.mono_size
            && s.is_finite()
        {
            self.mono_size = s.clamp(9.0, 22.0);
        }
        if let Some(s) = ui.body_size
            && s.is_finite()
        {
            self.body_size = s.clamp(9.0, 22.0);
        }
        if let Some(h) = ui.row_height
            && h.is_finite()
        {
            self.row_height = h.clamp(18.0, 40.0);
        }
    }
}

/// Lists built-in themes and installed `<name>.yazi` flavors from `yazi_dir`.
pub fn discover_theme_options(yazi_dir: Option<&Path>) -> Vec<ThemeOption> {
    let mut opts = vec![
        ThemeOption {
            id: "kaku-oled".to_owned(),
            label: "Kaku OLED".to_owned(),
        },
        ThemeOption {
            id: "kaku-light".to_owned(),
            label: "Kaku Light".to_owned(),
        },
        ThemeOption {
            id: "yazi-auto".to_owned(),
            label: "Yazi Flavor (auto)".to_owned(),
        },
    ];

    if let Some(dir) = yazi_dir {
        let flavors_dir = dir.join("flavors");
        if let Ok(entries) = fs::read_dir(&flavors_dir) {
            let mut names = Vec::new();
            for entry in entries.flatten() {
                let p = entry.path();
                if p.is_dir()
                    && let Some(fname) = p.file_name().and_then(|s| s.to_str())
                    && let Some(stem) = fname.strip_suffix(".yazi")
                    && p.join("flavor.toml").is_file()
                {
                    names.push(stem.to_owned());
                }
            }
            names.sort();
            for name in names {
                opts.push(ThemeOption {
                    id: format!("flavor:{name}"),
                    label: format!("Yazi: {name}"),
                });
            }
        }
    }

    opts
}

/// Resolves a theme by `id` (built-in, `yazi-auto`, or `flavor:<name>`) and applies `custom_toml`.
pub fn resolve_theme(
    id: &str,
    yazi_dir: Option<&Path>,
    custom_toml: Option<&Path>,
) -> GlazaTheme {
    let mut theme = match id {
        "kaku-oled" => GlazaTheme::kaku_oled(),
        "kaku-light" => GlazaTheme::kaku_light(),
        "yazi-auto" => load_yazi_auto_theme(yazi_dir).unwrap_or_else(GlazaTheme::kaku_oled),
        other => {
            if let Some(flavor_name) = other.strip_prefix("flavor:") {
                load_named_yazi_flavor(yazi_dir, flavor_name)
                    .unwrap_or_else(GlazaTheme::kaku_oled)
            } else {
                GlazaTheme::kaku_oled()
            }
        }
    };

    if let Some(path) = custom_toml
        && let Ok(raw) = fs::read_to_string(path)
        && let Ok(ov) = toml::from_str::<GlazaThemeOverrideToml>(&raw)
    {
        theme.apply_custom_overrides(&ov);
    }

    theme
}

fn load_yazi_auto_theme(yazi_dir: Option<&Path>) -> Option<GlazaTheme> {
    let dir = yazi_dir?;
    let theme_raw_str = fs::read_to_string(dir.join("theme.toml")).ok()?;
    let theme_toml = toml::from_str::<RawYaziThemeToml>(&theme_raw_str).ok()?;

    let flavor_name = theme_toml
        .flavor
        .dark
        .clone()
        .or_else(|| theme_toml.flavor.light.clone());

    let mut merged = if let Some(name) = flavor_name.as_deref() {
        load_flavor_toml(dir, name).unwrap_or_default()
    } else {
        RawYaziThemeToml::default()
    };
    merged.merge_from(theme_toml);

    let label = match flavor_name {
        Some(f) => format!("Yazi ({f})"),
        None => "Yazi theme.toml".to_owned(),
    };
    Some(GlazaTheme::from_yazi_raw(
        "yazi-auto".to_owned(),
        label,
        &merged,
    ))
}

fn load_named_yazi_flavor(yazi_dir: Option<&Path>, flavor_name: &str) -> Option<GlazaTheme> {
    let dir = yazi_dir?;
    let flavor = load_flavor_toml(dir, flavor_name)?;
    Some(GlazaTheme::from_yazi_raw(
        format!("flavor:{flavor_name}"),
        format!("Yazi: {flavor_name}"),
        &flavor,
    ))
}

fn load_flavor_toml(yazi_dir: &Path, flavor_name: &str) -> Option<RawYaziThemeToml> {
    let path = yazi_dir
        .join("flavors")
        .join(format!("{flavor_name}.yazi"))
        .join("flavor.toml");
    let raw = fs::read_to_string(path).ok()?;
    toml::from_str::<RawYaziThemeToml>(&raw).ok()
}
