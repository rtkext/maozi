//! Stateful theme manager for loading, selecting, and reloading themes.

use crate::{
    model::{MaoziTheme, ThemeOption},
    yazi_flavor::{discover_theme_options, resolve_theme},
};
use maozi_yazi_config::{MaoziConfig, discover_maozi_config_dir, discover_yazi_config_dir};
use std::path::PathBuf;

/// Manages active theme resolution, option discovery, and TOML config integration.
pub struct ThemeManager {
    pub active_id: String,
    pub theme: MaoziTheme,
    pub options: Vec<ThemeOption>,
    yazi_config_dir: Option<PathBuf>,
    maozi_theme_toml: Option<PathBuf>,
}

impl ThemeManager {
    /// Loads theme preferences from `MaoziConfig::load_from_env()` and resolves the active [`MaoziTheme`].
    pub fn load() -> Self {
        let maozi_cfg = MaoziConfig::load_from_env();
        Self::load_with_config(&maozi_cfg)
    }

    /// Resolves the active [`MaoziTheme`] from Yazi flavors, `theme.toml`, and `maozi_cfg.ui`.
    pub fn load_with_config(maozi_cfg: &MaoziConfig) -> Self {
        let yazi_config_dir = discover_yazi_config_dir();
        let maozi_dir = maozi_cfg
            .config_dir
            .clone()
            .or_else(discover_maozi_config_dir);
        let maozi_theme_toml = maozi_dir.as_ref().map(|d| d.join("theme.toml"));
        let active_id = maozi_cfg
            .ui
            .theme
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or("kaku-oled")
            .to_owned();

        let options = discover_theme_options(yazi_config_dir.as_deref());
        let mut theme = resolve_theme(
            &active_id,
            yazi_config_dir.as_deref(),
            maozi_theme_toml.as_deref(),
        );
        theme.apply_ui_config(&maozi_cfg.ui);

        Self {
            active_id: theme.id.clone(),
            theme,
            options,
            yazi_config_dir,
            maozi_theme_toml,
        }
    }

    /// Switches the active theme to `id`, updates `maozi_cfg`, and persists `config.toml`.
    pub fn set_theme(&mut self, id: &str, maozi_cfg: &mut MaoziConfig) {
        maozi_cfg.ui.theme = if id == "kaku-oled" {
            None
        } else {
            Some(id.to_owned())
        };
        maozi_cfg.save_config_toml();
        self.reload_with_id(id, maozi_cfg);
    }

    /// Re-discovers Yazi flavors and re-resolves the active theme from disk and `maozi_cfg`.
    pub fn reload(&mut self, maozi_cfg: &MaoziConfig) {
        self.yazi_config_dir = discover_yazi_config_dir();
        let id = maozi_cfg
            .ui
            .theme
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or("kaku-oled")
            .to_owned();
        self.reload_with_id(&id, maozi_cfg);
    }

    fn reload_with_id(&mut self, id: &str, maozi_cfg: &MaoziConfig) {
        self.options = discover_theme_options(self.yazi_config_dir.as_deref());
        let mut theme = resolve_theme(
            id,
            self.yazi_config_dir.as_deref(),
            self.maozi_theme_toml.as_deref(),
        );
        theme.apply_ui_config(&maozi_cfg.ui);
        self.active_id = theme.id.clone();
        self.theme = theme;
    }
}
