//! UI-agnostic theme models, presets, Yazi flavor resolution, and theme manager.

pub mod color;
pub mod manager;
pub mod model;
pub mod presets;
pub mod yazi_flavor;

pub use color::*;
pub use manager::*;
pub use model::*;
pub use yazi_flavor::*;

#[cfg(test)]
mod tests {
    use super::{RgbaColor, discover_theme_options, parse_yazi_color, resolve_theme};
    use std::fs;

    #[test]
    fn loads_yazi_flavors_and_custom_glaza_overrides() {
        assert_eq!(parse_yazi_color("#58d8ad"), Some(RgbaColor::from_rgb(88, 216, 173)));
        assert_eq!(parse_yazi_color("#fff"), Some(RgbaColor::WHITE));
        assert_eq!(parse_yazi_color("reset"), None);

        let dir = tempfile::tempdir().unwrap();
        let flavors = dir.path().join("flavors");
        fs::create_dir_all(flavors.join("catppuccin.yazi")).unwrap();
        fs::create_dir_all(flavors.join("paper.yazi")).unwrap();

        fs::write(
            dir.path().join("theme.toml"),
            "[flavor]\ndark = \"catppuccin\"\n",
        )
        .unwrap();

        fs::write(
            flavors.join("catppuccin.yazi/flavor.toml"),
            r##"
[mgr]
cwd = { fg = "#58d8ad" }
symlink_target = { fg = "#6d6d6d" }
border_style = { fg = "#3a3942" }
[tabs]
active = { fg = "#15141b", bg = "#8e6ad9" }
inactive = { fg = "#d5d4d6", bg = "#29263c" }
[mode]
normal_main = { fg = "#15141b", bg = "#8e6ad9" }
select_main = { fg = "#15141b", bg = "#58d8ad" }
unset_main = { fg = "#15141b", bg = "#daae76" }
[which]
mask = { bg = "#1f1d28" }
cand = { fg = "#58d8ad" }
desc = { fg = "#d383da" }
[filetype]
rules = [
  { url = "*/", fg = "#90c9e6" },
  { url = "*", is = "exec", fg = "#58d8ad" },
]
"##,
        )
        .unwrap();

        fs::write(
            flavors.join("paper.yazi/flavor.toml"),
            r##"
[tabs]
active = { fg = "#fffcf0", bg = "#5e3db3" }
inactive = { fg = "#403e3c", bg = "#e8e6db" }
[which]
mask = { bg = "#f4f1ea" }
"##,
        )
        .unwrap();

        let opts = discover_theme_options(Some(dir.path()));
        assert!(opts.iter().any(|o| o.id == "flavor:catppuccin"));
        assert!(opts.iter().any(|o| o.id == "flavor:paper"));

        let auto_theme = resolve_theme("yazi-auto", Some(dir.path()), None);
        assert!(!auto_theme.is_light);
        assert_eq!(auto_theme.accent, RgbaColor::from_rgb(142, 106, 217));
        assert_eq!(auto_theme.blue, RgbaColor::from_rgb(144, 201, 230));
        assert_eq!(auto_theme.green, RgbaColor::from_rgb(88, 216, 173));

        let light_theme = resolve_theme("flavor:paper", Some(dir.path()), None);
        assert!(light_theme.is_light);

        let override_path = dir.path().join("glaza_theme.toml");
        fs::write(
            &override_path,
            "accent = \"#ff0080\"\nrow_height = 28.0\n",
        )
        .unwrap();
        let overridden = resolve_theme("kaku-oled", Some(dir.path()), Some(&override_path));
        assert_eq!(overridden.accent, RgbaColor::from_rgb(255, 0, 128));
        assert_eq!(overridden.row_height, 28.0);
    }
}
