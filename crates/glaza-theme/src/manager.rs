//! Stateful theme manager for loading, selecting, and reloading themes.

use crate::{
    model::{GlazaTheme, ThemeOption},
    yazi_flavor::{discover_theme_options, resolve_theme},
};
use glaza_yazi_config::{GlazaConfig, discover_glaza_config_dir, discover_yazi_config_dir};
use std::path::PathBuf;

/// Manages active theme resolution, option discovery, and TOML config integration.
pub struct ThemeManager {
    pub active_id: String,
    pub theme: GlazaTheme,
    pub options: Vec<ThemeOption>,
    yazi_config_dir: Option<PathBuf>,
    glaza_theme_toml: Option<PathBuf>,
}

impl ThemeManager {
    /// Loads theme preferences from `GlazaConfig::load_from_env()` and resolves the active [`GlazaTheme`].
    pub fn load() -> Self {
        let glaza_cfg = GlazaConfig::load_from_env();
        Self::load_with_config(&glaza_cfg)
    }

    /// Resolves the active [`GlazaTheme`] from Yazi flavors, `theme.toml`, and `glaza_cfg.ui`.
    pub fn load_with_config(glaza_cfg: &GlazaConfig) -> Self {
        let yazi_config_dir = discover_yazi_config_dir();
        let glaza_dir = glaza_cfg
            .config_dir
            .clone()
            .or_else(discover_glaza_config_dir);
        let glaza_theme_toml = glaza_dir.as_ref().map(|d| d.join("theme.toml"));
        let active_id = glaza_cfg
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
            glaza_theme_toml.as_deref(),
        );
        theme.apply_ui_config(&glaza_cfg.ui);

        Self {
            active_id: theme.id.clone(),
            theme,
            options,
            yazi_config_dir,
            glaza_theme_toml,
        }
    }

    /// Switches the active theme to `id`, updates `glaza_cfg`, and persists `config.toml`.
    pub fn set_theme(&mut self, id: &str, glaza_cfg: &mut GlazaConfig) {
        glaza_cfg.ui.theme = if id == "kaku-oled" {
            None
        } else {
            Some(id.to_owned())
        };
        glaza_cfg.save_config_toml();
        self.reload_with_id(id, glaza_cfg);
    }

    /// Re-discovers Yazi flavors and re-resolves the active theme from disk and `glaza_cfg`.
    pub fn reload(&mut self, glaza_cfg: &GlazaConfig) {
        self.yazi_config_dir = discover_yazi_config_dir();
        let id = glaza_cfg
            .ui
            .theme
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or("kaku-oled")
            .to_owned();
        self.reload_with_id(&id, glaza_cfg);
    }

    fn reload_with_id(&mut self, id: &str, glaza_cfg: &GlazaConfig) {
        self.options = discover_theme_options(self.yazi_config_dir.as_deref());
        let mut theme = resolve_theme(
            id,
            self.yazi_config_dir.as_deref(),
            self.glaza_theme_toml.as_deref(),
        );
        theme.apply_ui_config(&glaza_cfg.ui);
        self.active_id = theme.id.clone();
        self.theme = theme;
    }
}
