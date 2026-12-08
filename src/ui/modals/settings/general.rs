use super::{
    ModalCtx,
    config_files::{open_file_editor, starter_template},
    widgets::{tui_bool_row, tui_key_label, tui_section_header, tui_stepper_usize},
};
use crate::{state::ConfigEditorState, ui::theme_bridge::UiTheme};
use eframe::egui::{self, FontId, RichText, Stroke, Ui};
use glaza_platform::{KNOWN_TERMINAL_APPS, default_terminal_app};
use glaza_yazi_config::{SUPPORTED_SORT_KEYS, escape_toml_str};

const LINEMODE_OPTIONS: &[(&str, &str)] = &[
    ("size", "size"),
    ("mtime", "mtime"),
    ("btime", "btime"),
    ("permissions", "permissions"),
    ("owner", "owner"),
    ("none", "none"),
];

pub(super) fn draw_general_tab(
    mc: &mut ModalCtx<'_>,
    ui: &mut Ui,
    write_to_yazi: &mut bool,
    editor: &mut Option<ConfigEditorState>,
    t: &UiTheme,
) {
    tui_section_header(ui, "[mgr] Directory & Sorting (Yazi + Glaza Overlay)", t);
    ui.horizontal(|ui| {
        ui.label(
            RichText::new("Save target:")
                .monospace()
                .size(11.0)
                .color(t.text_muted),
        );
        ui.selectable_value(
            write_to_yazi,
            false,
            RichText::new("Glaza Overlay (config.toml)").monospace().size(11.0),
        );
        ui.selectable_value(
            write_to_yazi,
            true,
            RichText::new("Yazi Base (yazi.toml)").monospace().size(11.0),
        );
        if let Some(yazi_dir) = mc.app.yazi_base_config.config_dir.clone()
            && ui
                .small_button("Edit yazi.toml")
                .on_hover_text("Open ~/.config/yazi/yazi.toml in inline editor")
                .clicked()
        {
            *editor = Some(open_file_editor(
                &yazi_dir.join("yazi.toml"),
                true,
                true,
                starter_template("yazi.toml", mc),
            ));
        }
    });
    ui.label(
        RichText::new(if *write_to_yazi {
            "Edits below update ~/.config/yazi/yazi.toml directly (preserving comments & other sections)."
        } else {
            "Base defaults come from ~/.config/yazi/yazi.toml. Edits below save to ~/.config/glaza/config.toml."
        })
        .monospace()
        .size(11.0)
        .color(t.text_dim),
    );
    ui.add_space(4.0);

    let mut mgr_changed = false;
    let mut yazi_updates: Vec<(&'static str, &'static str, String)> = Vec::new();
    let eff = mc.app.yazi_config.mgr.clone();

    if let Some(next) = tui_bool_row(
        ui,
        "mgr.show_hidden",
        "Show hidden dotfiles",
        eff.show_hidden,
        mc.app.glaza_config.mgr.show_hidden.is_some(),
        t,
    ) {
        if *write_to_yazi {
            yazi_updates.push(("mgr", "show_hidden", next.to_string()));
        } else {
            mc.app.glaza_config.mgr.show_hidden = Some(next);
            mgr_changed = true;
        }
    }

    if let Some(next) = tui_bool_row(
        ui,
        "mgr.show_symlink",
        "Show symlink targets",
        eff.show_symlink,
        mc.app.glaza_config.mgr.show_symlink.is_some(),
        t,
    ) {
        if *write_to_yazi {
            yazi_updates.push(("mgr", "show_symlink", next.to_string()));
        } else {
            mc.app.glaza_config.mgr.show_symlink = Some(next);
            mgr_changed = true;
        }
    }

    ui.horizontal(|ui| {
        tui_key_label(ui, "mgr.sort_by", mc.app.glaza_config.mgr.sort_by.is_some(), t);
        let mut next_sort = eff.sort_by.clone();
        egui::ComboBox::from_id_salt("settings_sort_by")
            .width(140.0)
            .selected_text(RichText::new(&next_sort).monospace().size(11.5))
            .show_ui(ui, |ui| {
                for &key in SUPPORTED_SORT_KEYS {
                    ui.selectable_value(&mut next_sort, key.to_owned(), key);
                }
            });
        if next_sort != eff.sort_by {
            if *write_to_yazi {
                yazi_updates.push((
                    "mgr",
                    "sort_by",
                    format!("\"{}\"", escape_toml_str(&next_sort)),
                ));
            } else {
                mc.app.glaza_config.mgr.sort_by = Some(next_sort);
                mgr_changed = true;
            }
        }
        ui.label(
            RichText::new("Default directory sort order")
                .monospace()
                .size(11.0)
                .color(t.text_muted),
        );
    });

    if let Some(next) = tui_bool_row(
        ui,
        "mgr.sort_reverse",
        "Reverse sort order",
        eff.sort_reverse,
        mc.app.glaza_config.mgr.sort_reverse.is_some(),
        t,
    ) {
        if *write_to_yazi {
            yazi_updates.push(("mgr", "sort_reverse", next.to_string()));
        } else {
            mc.app.glaza_config.mgr.sort_reverse = Some(next);
            mgr_changed = true;
        }
    }

    if let Some(next) = tui_bool_row(
        ui,
        "mgr.sort_dir_first",
        "List directories before files",
        eff.sort_dir_first,
        mc.app.glaza_config.mgr.sort_dir_first.is_some(),
        t,
    ) {
        if *write_to_yazi {
            yazi_updates.push(("mgr", "sort_dir_first", next.to_string()));
        } else {
            mc.app.glaza_config.mgr.sort_dir_first = Some(next);
            mgr_changed = true;
        }
    }

    if let Some(next) = tui_bool_row(
        ui,
        "mgr.sort_sensitive",
        "Case-sensitive sorting",
        eff.sort_sensitive,
        mc.app.glaza_config.mgr.sort_sensitive.is_some(),
        t,
    ) {
        if *write_to_yazi {
            yazi_updates.push(("mgr", "sort_sensitive", next.to_string()));
        } else {
            mc.app.glaza_config.mgr.sort_sensitive = Some(next);
            mgr_changed = true;
        }
    }

    if let Some(next) = tui_bool_row(
        ui,
        "mgr.sort_translit",
        "Transliterate filenames when sorting",
        eff.sort_translit,
        mc.app.glaza_config.mgr.sort_translit.is_some(),
        t,
    ) {
        if *write_to_yazi {
            yazi_updates.push(("mgr", "sort_translit", next.to_string()));
        } else {
            mc.app.glaza_config.mgr.sort_translit = Some(next);
            mgr_changed = true;
        }
    }

    ui.horizontal(|ui| {
        tui_key_label(ui, "mgr.linemode", mc.app.glaza_config.mgr.linemode.is_some(), t);
        let mut next_lm = eff.linemode.clone();
        egui::ComboBox::from_id_salt("settings_linemode")
            .width(140.0)
            .selected_text(RichText::new(&next_lm).monospace().size(11.5))
            .show_ui(ui, |ui| {
                for &(val, label) in LINEMODE_OPTIONS {
                    ui.selectable_value(&mut next_lm, val.to_owned(), label);
                }
            });
        if next_lm != eff.linemode {
            if *write_to_yazi {
                yazi_updates.push((
                    "mgr",
                    "linemode",
                    format!("\"{}\"", escape_toml_str(&next_lm)),
                ));
            } else {
                mc.app.glaza_config.mgr.linemode = Some(next_lm);
                mgr_changed = true;
            }
        }
        ui.label(
            RichText::new("Right-column file metadata")
                .monospace()
                .size(11.0)
                .color(t.text_muted),
        );
    });

    ui.horizontal(|ui| {
        tui_key_label(ui, "mgr.scrolloff", mc.app.glaza_config.mgr.scrolloff.is_some(), t);
        if let Some(next) = tui_stepper_usize(ui, "scrolloff", eff.scrolloff, 0, 20, t) {
            if *write_to_yazi {
                yazi_updates.push(("mgr", "scrolloff", next.to_string()));
            } else {
                mc.app.glaza_config.mgr.scrolloff = Some(next);
                mgr_changed = true;
            }
        }
        ui.label(
            RichText::new("Rows kept around cursor")
                .monospace()
                .size(11.0)
                .color(t.text_muted),
        );
    });

    ui.horizontal(|ui| {
        tui_key_label(ui, "mgr.ratio", mc.app.glaza_config.mgr.ratio.is_some(), t);
        let mut ratio = eff.ratio;
        let mut ratio_changed = false;
        for (idx, tag) in [(0, "parent"), (1, "cur"), (2, "prev")] {
            ui.label(RichText::new(tag).monospace().size(10.5).color(t.text_muted));
            if let Some(next) = tui_stepper_usize(ui, tag, ratio[idx] as usize, 1, 12, t) {
                ratio[idx] = next as u16;
                ratio_changed = true;
            }
        }
        if ratio_changed {
            if *write_to_yazi {
                yazi_updates.push((
                    "mgr",
                    "ratio",
                    format!("[{}, {}, {}]", ratio[0], ratio[1], ratio[2]),
                ));
            } else {
                mc.app.glaza_config.mgr.ratio = Some(ratio);
                mgr_changed = true;
            }
        }
    });

    ui.add_space(10.0);
    tui_section_header(ui, "[preview] & [ui] Layout", t);

    let show_preview_default = mc.app.glaza_config.ui.show_preview.unwrap_or(mc.app.preview.show_preview);
    if let Some(next) = tui_bool_row(
        ui,
        "ui.show_preview",
        "Show preview pane on startup",
        show_preview_default,
        mc.app.glaza_config.ui.show_preview.is_some(),
        t,
    ) {
        mc.app.glaza_config.ui.show_preview = Some(next);
        mc.app.preview.show_preview = next;
        mc.app.glaza_config.save_config_toml();
    }

    let show_meta_default = mc.app.glaza_config.ui.show_metadata.unwrap_or(mc.app.preview.show_metadata);
    if let Some(next) = tui_bool_row(
        ui,
        "ui.show_metadata",
        "Show bottom metadata block in preview",
        show_meta_default,
        mc.app.glaza_config.ui.show_metadata.is_some(),
        t,
    ) {
        mc.app.glaza_config.ui.show_metadata = Some(next);
        mc.app.preview.show_metadata = next;
        mc.app.glaza_config.save_config_toml();
    }

    let ql_max_mb = mc.app.glaza_config.ui.effective_quicklook_max_mb();
    ui.horizontal(|ui| {
        tui_key_label(
            ui,
            "ui.quicklook_max_mb",
            mc.app.glaza_config.ui.quicklook_max_mb.is_some(),
            t,
        );
        let mut next_mb: Option<u64> = None;
        if ui.small_button("−8").clicked() {
            next_mb = Some(ql_max_mb.saturating_sub(8).max(1));
        }
        ui.label(
            RichText::new(format!("{ql_max_mb} MB"))
                .monospace()
                .size(11.5)
                .strong()
                .color(t.text_bright),
        );
        if ui.small_button("+8").clicked() {
            next_mb = Some((ql_max_mb + 8).min(1024));
        }
        for preset in [24u64, 64, 128, 256] {
            let active = ql_max_mb == preset;
            if ui
                .add(
                    egui::Button::new(
                        RichText::new(format!("{preset}M"))
                            .monospace()
                            .size(10.5)
                            .color(if active { t.accent } else { t.text_dim }),
                    )
                    .fill(t.panel_bg)
                    .stroke(Stroke::new(1.0, if active { t.accent } else { t.border })),
                )
                .clicked()
            {
                next_mb = Some(preset);
            }
        }
        if let Some(mb) = next_mb {
            mc.app.glaza_config.ui.quicklook_max_mb = Some(mb);
            mc.app.glaza_config.save_config_toml();
        }
    });

    let term_app = mc.app.glaza_config.ui.effective_terminal_app().to_owned();
    let default_term = default_terminal_app();
    let mut term_buf = term_app.clone();
    ui.horizontal(|ui| {
        tui_key_label(
            ui,
            "ui.terminal_app",
            mc.app.glaza_config.ui.terminal_app.is_some(),
            t,
        );
        let resp = ui.add(
            egui::TextEdit::singleline(&mut term_buf)
                .desired_width(145.0)
                .font(FontId::monospace(11.5))
                .hint_text(format!("{default_term} / WezTerm / Alacritty")),
        );
        if resp.changed() {
            let trimmed = term_buf.trim().to_owned();
            mc.app.glaza_config.ui.terminal_app =
                if trimmed.is_empty() || trimmed == default_term {
                    None
                } else {
                    Some(trimmed)
                };
            mc.app.glaza_config.save_config_toml();
        }
        egui::ComboBox::from_id_salt("settings_terminal_app_presets")
            .width(105.0)
            .selected_text(RichText::new("Presets").monospace().size(10.5))
            .show_ui(ui, |ui| {
                for &preset in KNOWN_TERMINAL_APPS {
                    let active = term_app == preset;
                    if ui.selectable_label(active, preset).clicked() {
                        mc.app.glaza_config.ui.terminal_app = if preset == default_term {
                            None
                        } else {
                            Some(preset.to_owned())
                        };
                        mc.app.glaza_config.save_config_toml();
                    }
                }
            });
        ui.label(
            RichText::new("Terminal for external shell")
                .monospace()
                .size(11.0)
                .color(t.text_muted),
        );
    });

    let prev_tab = mc.app.yazi_config.preview.tab_size;
    ui.horizontal(|ui| {
        tui_key_label(
            ui,
            "preview.tab_size",
            mc.app.glaza_config.preview.tab_size.is_some(),
            t,
        );
        if let Some(next) = tui_stepper_usize(ui, "tab_size", prev_tab, 1, 16, t) {
            if *write_to_yazi {
                yazi_updates.push(("preview", "tab_size", next.to_string()));
            } else {
                mc.app.glaza_config.preview.tab_size = Some(next);
                mgr_changed = true;
            }
        }
        ui.label(
            RichText::new("Spaces per tab in code previews")
                .monospace()
                .size(11.0)
                .color(t.text_muted),
        );
    });

    for (sec, key, val) in yazi_updates {
        mc.app.apply_yazi_toml_key_live(sec, key, &val, mc.ctx);
    }
    if mgr_changed {
        mc.app.apply_mgr_overlay_live(mc.ctx);
    }

    ui.add_space(10.0);
    ui.horizontal(|ui| {
        let has_overlay = !mc.app.glaza_config.mgr.is_empty()
            || !mc.app.glaza_config.preview.is_empty()
            || mc.app.glaza_config.ui.show_preview.is_some()
            || mc.app.glaza_config.ui.show_metadata.is_some()
            || mc.app.glaza_config.ui.quicklook_max_mb.is_some()
            || mc.app.glaza_config.ui.terminal_app.is_some();
        if ui
            .add_enabled(
                has_overlay,
                egui::Button::new(
                    RichText::new("Reset Glaza [mgr]/[preview] Overlay")
                        .monospace()
                        .size(11.5),
                ),
            )
            .clicked()
        {
            mc.app.glaza_config.mgr = Default::default();
            mc.app.glaza_config.preview = Default::default();
            mc.app.glaza_config.ui.show_preview = None;
            mc.app.glaza_config.ui.show_metadata = None;
            mc.app.glaza_config.ui.quicklook_max_mb = None;
            mc.app.glaza_config.ui.terminal_app = None;
            mc.app.apply_mgr_overlay_live(mc.ctx);
            mc.app
                .show_toast("Cleared Glaza [mgr]/[preview] overrides — using Yazi defaults", false);
        }
    });
}
