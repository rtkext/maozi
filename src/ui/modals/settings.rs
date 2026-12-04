use super::ModalCtx;
use crate::{
    app::extract_combos_from_events,
    state::{ConfigEditorState, CustomRuleDraft, SettingsTab},
    ui::{theme_bridge::UiTheme, widgets::draw_pill},
};
use eframe::egui::{
    self, Align, Color32, CornerRadius, FontId, Frame, Key, Layout, Margin, Pos2, RichText,
    ScrollArea, Sense, Stroke, Ui, Vec2,
};
use glaza_keymap::{ACTION_DEFS, ActionId, BindingOrigin, KeymapMode};
use glaza_platform::{open_with_default, reveal_in_finder};
use glaza_yazi_config::{
    SUPPORTED_SORT_KEYS, discover_bundled_plugins, discover_glaza_config_dir, escape_toml_str,
    install_all_bundled_plugins, install_bundled_plugin, is_bundled_plugin_installed_in,
    split_command_args, validate_toml_str,
};
use std::{fs, path::Path};

const LINEMODE_OPTIONS: &[(&str, &str)] = &[
    ("size", "size"),
    ("mtime", "mtime"),
    ("btime", "btime"),
    ("permissions", "permissions"),
    ("owner", "owner"),
    ("none", "none"),
];

/// Renders the terminal-styled configuration modal (`Cmd+,` / `F1` / gear button).
#[expect(clippy::too_many_arguments)]
pub(super) fn draw_settings(
    mc: &mut ModalCtx<'_>,
    ui: &mut Ui,
    tab: &mut SettingsTab,
    filter: &mut String,
    capturing: &mut Option<ActionId>,
    recorded: &mut Vec<String>,
    editor: &mut Option<ConfigEditorState>,
    plugin_args: &mut String,
    write_to_yazi: &mut bool,
    custom_rule: &mut CustomRuleDraft,
) {
    let t = mc.theme;
    ui.spacing_mut().item_spacing = Vec2::ZERO;

    ui.vertical(|ui| {
        let total_w = ui.available_width().clamp(680.0, 1100.0);
        draw_terminal_titlebar(mc, ui, total_w, t);

        let avail_h = (ui.available_height() - 26.0).clamp(340.0, 760.0);
        ui.allocate_ui_with_layout(
            Vec2::new(total_w, avail_h),
            Layout::left_to_right(Align::Min),
            |ui| {
                draw_sidebar_rail(mc, ui, tab, editor, t, avail_h);
                draw_content_pane(
                    mc,
                    ui,
                    *tab,
                    filter,
                    capturing,
                    recorded,
                    editor,
                    plugin_args,
                    write_to_yazi,
                    custom_rule,
                    t,
                    avail_h,
                );
            },
        );

        draw_terminal_statusline(ui, total_w, t);
    });
}

fn draw_terminal_titlebar(mc: &mut ModalCtx<'_>, ui: &mut Ui, total_w: f32, t: &UiTheme) {
    let frame_resp = Frame::new()
        .fill(t.toolbar_bg)
        .corner_radius(CornerRadius {
            nw: 10,
            ne: 10,
            sw: 0,
            se: 0,
        })
        .inner_margin(Margin::symmetric(12, 7))
        .show(ui, |ui| {
            ui.set_width((total_w - 24.0).max(200.0));
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 7.0;

                draw_pill(ui, ">_", t.elevated_bg, t.accent);
                ui.label(
                    RichText::new("glaza config")
                        .monospace()
                        .size(12.0)
                        .strong()
                        .color(t.text_bright),
                );
                ui.label(
                    RichText::new("~/.config/yazi + ~/.config/glaza")
                        .monospace()
                        .size(11.0)
                        .color(t.text_muted),
                );

                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    if ui
                        .add(
                            egui::Button::new(
                                RichText::new("×")
                                    .monospace()
                                    .size(13.0)
                                    .color(t.text_dim),
                            )
                            .fill(t.elevated_bg)
                            .stroke(Stroke::new(1.0, t.border))
                            .corner_radius(CornerRadius::same(4)),
                        )
                        .on_hover_text("Close (Esc)")
                        .clicked()
                    {
                        *mc.close_win = true;
                    }
                    Frame::new()
                        .fill(t.elevated_bg)
                        .stroke(Stroke::new(1.0, t.border))
                        .corner_radius(CornerRadius::same(4))
                        .inner_margin(Margin::symmetric(6, 1))
                        .show(ui, |ui| {
                            ui.label(
                                RichText::new("Esc")
                                    .monospace()
                                    .size(10.5)
                                    .color(t.text_muted),
                            );
                        });
                    if ui
                        .add(
                            egui::Button::new(
                                RichText::new("↻ Reload")
                                    .monospace()
                                    .size(11.0)
                                    .color(t.text_dim),
                            )
                            .fill(t.elevated_bg)
                            .stroke(Stroke::new(1.0, t.border))
                            .corner_radius(CornerRadius::same(4)),
                        )
                        .on_hover_text("Reload ~/.config/yazi and ~/.config/glaza from disk")
                        .clicked()
                    {
                        mc.app.reload_all_configs(mc.ctx);
                        mc.app.show_toast("Reloaded Yazi + Glaza configs", false);
                    }
                });
            });
        });

    let rect = frame_resp.response.rect;
    ui.painter().line_segment(
        [
            Pos2::new(rect.left(), rect.bottom()),
            Pos2::new(rect.right(), rect.bottom()),
        ],
        Stroke::new(1.0, t.border),
    );
}

fn draw_sidebar_rail(
    _mc: &mut ModalCtx<'_>,
    ui: &mut Ui,
    tab: &mut SettingsTab,
    editor: &mut Option<ConfigEditorState>,
    t: &UiTheme,
    height: f32,
) {
    let rail_w = 188.0;
    let frame_resp = Frame::new()
        .fill(t.panel_bg)
        .inner_margin(Margin::symmetric(10, 12))
        .show(ui, |ui| {
            ui.vertical(|ui| {
                ui.set_width(rail_w - 20.0);
                ui.set_min_height((height - 24.0).max(120.0));
                ui.spacing_mut().item_spacing.y = 4.0;

                ui.label(
                    RichText::new("$ glaza config")
                        .monospace()
                        .size(11.5)
                        .strong()
                        .color(t.accent),
                );
                ui.add_space(6.0);

                let items = [
                    (SettingsTab::General, "1", "General", "[mgr] / [preview]"),
                    (SettingsTab::Appearance, "2", "Appearance", "theme & font"),
                    (SettingsTab::Keybindings, "3", "Keybindings", "keymap.toml"),
                    (SettingsTab::Plugins, "4", "Plugins", "init.lua / .yazi"),
                    (SettingsTab::ConfigFiles, "5", "Config Files", "yazi + glaza"),
                ];

                for (item_tab, num, title, sub) in items {
                    let active = *tab == item_tab;
                    let bg = if active {
                        t.elevated_bg
                    } else {
                        Color32::TRANSPARENT
                    };
                    let stroke = if active {
                        Stroke::new(1.0, t.border_strong)
                    } else {
                        Stroke::NONE
                    };
                    let item_resp = Frame::new()
                        .fill(bg)
                        .stroke(stroke)
                        .corner_radius(CornerRadius::same(6))
                        .inner_margin(Margin::symmetric(8, 6))
                        .show(ui, |ui| {
                            ui.set_width(rail_w - 38.0);
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new(num)
                                        .monospace()
                                        .size(11.0)
                                        .color(if active { t.accent } else { t.text_muted }),
                                );
                                ui.add_space(6.0);
                                ui.vertical(|ui| {
                                    ui.spacing_mut().item_spacing.y = 1.0;
                                    ui.label(
                                        RichText::new(title)
                                            .monospace()
                                            .size(12.0)
                                            .strong()
                                            .color(if active { t.text_bright } else { t.text_dim }),
                                    );
                                    ui.label(
                                        RichText::new(sub)
                                            .monospace()
                                            .size(10.0)
                                            .color(t.text_muted),
                                    );
                                });
                            });
                        })
                        .response
                        .interact(Sense::click());

                    if active {
                        let r = item_resp.rect;
                        ui.painter().line_segment(
                            [
                                Pos2::new(r.left() + 1.5, r.top() + 5.0),
                                Pos2::new(r.left() + 1.5, r.bottom() - 5.0),
                            ],
                            Stroke::new(2.5, t.accent),
                        );
                    }

                    if item_resp.clicked() {
                        *tab = item_tab;
                        *editor = None;
                    }
                }

                ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
                    ui.spacing_mut().item_spacing.y = 3.0;
                    ui.label(
                        RichText::new("2  ~/.config/glaza")
                            .monospace()
                            .size(10.5)
                            .color(t.amber),
                    );
                    ui.label(
                        RichText::new("1  ~/.config/yazi")
                            .monospace()
                            .size(10.5)
                            .color(t.cyan),
                    );
                    ui.label(
                        RichText::new("LAYER STACK")
                            .monospace()
                            .size(10.0)
                            .strong()
                            .color(t.text_muted),
                    );
                });
            });
        });

    let rail_rect = frame_resp.response.rect;
    ui.painter().line_segment(
        [
            Pos2::new(rail_rect.right(), rail_rect.top()),
            Pos2::new(rail_rect.right(), rail_rect.bottom()),
        ],
        Stroke::new(1.0, t.border),
    );
}

#[expect(clippy::too_many_arguments)]
fn draw_content_pane(
    mc: &mut ModalCtx<'_>,
    ui: &mut Ui,
    tab: SettingsTab,
    filter: &mut String,
    capturing: &mut Option<ActionId>,
    recorded: &mut Vec<String>,
    editor: &mut Option<ConfigEditorState>,
    plugin_args: &mut String,
    write_to_yazi: &mut bool,
    custom_rule: &mut CustomRuleDraft,
    t: &UiTheme,
    height: f32,
) {
    let pane_w = ui.available_width().max(320.0);
    let inner_w = (pane_w - 28.0).max(280.0);
    let inner_h = (height - 28.0).max(120.0);
    Frame::new()
        .fill(t.bg)
        .inner_margin(Margin::same(14))
        .show(ui, |ui| {
            ui.vertical(|ui| {
                ui.set_width(inner_w);
                ui.set_min_height(inner_h);
                ui.spacing_mut().item_spacing = Vec2::new(8.0, 6.0);

                if editor.is_some() {
                    draw_config_editor(mc, ui, editor, inner_h, t);
                    return;
                }

                ScrollArea::vertical()
                    .max_height(inner_h)
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.vertical(|ui| {
                            ui.set_width(inner_w);
                            ui.spacing_mut().item_spacing = Vec2::new(8.0, 6.0);
                            match tab {
                                SettingsTab::General => {
                                    draw_general_tab(mc, ui, write_to_yazi, editor, t);
                                }
                                SettingsTab::Appearance => draw_appearance_tab(mc, ui, t),
                                SettingsTab::Keybindings => {
                                    draw_keybindings_tab(
                                        mc,
                                        ui,
                                        filter,
                                        capturing,
                                        recorded,
                                        editor,
                                        custom_rule,
                                        t,
                                    );
                                }
                                SettingsTab::Plugins => {
                                    draw_plugins_tab(mc, ui, plugin_args, t);
                                }
                                SettingsTab::ConfigFiles => {
                                    draw_config_files_tab(mc, ui, editor, t)
                                }
                            }
                        });
                    });
            });
        });
}

fn draw_general_tab(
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
            || mc.app.glaza_config.ui.quicklook_max_mb.is_some();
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
            mc.app.glaza_config.ui.quicklook_max_mb = None;
            mc.app.apply_mgr_overlay_live(mc.ctx);
            mc.app
                .show_toast("Cleared Glaza [mgr]/[preview] overrides — using Yazi defaults", false);
        }
    });
}

fn draw_appearance_tab(mc: &mut ModalCtx<'_>, ui: &mut Ui, t: &UiTheme) {
    tui_section_header(ui, "Color Scheme & Yazi Flavors", t);
    ui.label(
        RichText::new("Select a built-in theme, your ~/.config/yazi/theme.toml, or an installed flavor.")
            .monospace()
            .size(11.0)
            .color(t.text_dim),
    );
    ui.add_space(4.0);

    let active_id = mc.app.theme_mgr.active_id.clone();
    let options = mc.app.theme_mgr.options.clone();
    let mut picked_theme: Option<String> = None;

    for opt in options {
        let is_active = opt.id == active_id;
        let row_bg = if is_active {
            t.elevated_bg
        } else {
            t.panel_bg
        };
        let row_stroke = Stroke::new(
            1.0,
            if is_active { t.accent } else { t.border },
        );
        let resp = Frame::new()
            .fill(row_bg)
            .stroke(row_stroke)
            .corner_radius(CornerRadius::same(6))
            .inner_margin(Margin::symmetric(10, 6))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(if is_active { "●" } else { "○" })
                            .monospace()
                            .size(12.0)
                            .color(if is_active { t.accent } else { t.text_muted }),
                    );
                    ui.label(
                        RichText::new(&opt.label)
                            .monospace()
                            .size(12.0)
                            .strong()
                            .color(if is_active { t.text_bright } else { t.text }),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(
                            RichText::new(&opt.id)
                                .monospace()
                                .size(10.5)
                                .color(t.text_muted),
                        );
                    });
                });
            })
            .response
            .interact(Sense::click());

        if resp.clicked() && !is_active {
            picked_theme = Some(opt.id);
        }
    }

    if let Some(id) = picked_theme {
        mc.app.set_theme(&id, mc.ctx);
    }

    ui.add_space(6.0);
    // Live palette preview strip
    Frame::new()
        .fill(t.panel_bg)
        .stroke(Stroke::new(1.0, t.border))
        .corner_radius(CornerRadius::same(6))
        .inner_margin(Margin::symmetric(10, 7))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("PALETTE")
                        .monospace()
                        .size(10.5)
                        .color(t.text_muted),
                );
                ui.add_space(6.0);
                for (name, col) in [
                    ("bg", t.bg),
                    ("acc", t.accent),
                    ("blu", t.blue),
                    ("cyn", t.cyan),
                    ("grn", t.green),
                    ("amb", t.amber),
                    ("pur", t.purple),
                    ("red", t.red),
                ] {
                    let (swatch_r, _) = ui.allocate_exact_size(Vec2::new(12.0, 12.0), Sense::hover());
                    ui.painter().rect(
                        swatch_r,
                        CornerRadius::same(3),
                        col,
                        Stroke::new(1.0, t.border_strong),
                        egui::StrokeKind::Inside,
                    );
                    ui.label(
                        RichText::new(name)
                            .monospace()
                            .size(10.5)
                            .color(t.text_dim),
                    );
                }
            });
        });

    ui.add_space(10.0);
    tui_section_header(ui, "Typography & Density ([ui] in config.toml)", t);

    let mut ui_changed = false;
    let mut reload_font = false;
    let cur_theme = mc.app.theme_mgr.theme.clone();

    let mut font_buf = mc
        .app
        .glaza_config
        .ui
        .font_family
        .clone()
        .unwrap_or_default();
    ui.horizontal(|ui| {
        tui_key_label(
            ui,
            "ui.font_family",
            mc.app.glaza_config.ui.font_family.is_some(),
            t,
        );
        let resp = ui.add(
            egui::TextEdit::singleline(&mut font_buf)
                .desired_width(190.0)
                .font(FontId::monospace(11.5))
                .hint_text("CascadiaCode / JetBrainsMono-Regular"),
        );
        if resp.changed() {
            let trimmed = font_buf.trim().to_owned();
            mc.app.glaza_config.ui.font_family = if trimmed.is_empty() {
                None
            } else {
                Some(trimmed)
            };
        }
        if ui.button("Apply Font").clicked() {
            ui_changed = true;
            reload_font = true;
        }
        if mc.app.glaza_config.ui.font_family.is_some() && ui.button("Default").clicked() {
            mc.app.glaza_config.ui.font_family = None;
            ui_changed = true;
            reload_font = true;
        }
    });

    ui.horizontal(|ui| {
        tui_key_label(
            ui,
            "ui.mono_size",
            mc.app.glaza_config.ui.mono_size.is_some(),
            t,
        );
        if let Some(next) = tui_stepper_f32(ui, "mono_size", cur_theme.mono_size, 0.5, 9.0, 22.0, t) {
            mc.app.glaza_config.ui.mono_size = Some(next);
            ui_changed = true;
        }
        ui.label(
            RichText::new("pt monospace")
                .monospace()
                .size(11.0)
                .color(t.text_muted),
        );
    });

    ui.horizontal(|ui| {
        tui_key_label(
            ui,
            "ui.body_size",
            mc.app.glaza_config.ui.body_size.is_some(),
            t,
        );
        if let Some(next) = tui_stepper_f32(ui, "body_size", cur_theme.body_size, 0.5, 9.0, 22.0, t) {
            mc.app.glaza_config.ui.body_size = Some(next);
            ui_changed = true;
        }
        ui.label(
            RichText::new("pt UI text")
                .monospace()
                .size(11.0)
                .color(t.text_muted),
        );
    });

    ui.horizontal(|ui| {
        tui_key_label(
            ui,
            "ui.row_height",
            mc.app.glaza_config.ui.row_height.is_some(),
            t,
        );
        if let Some(next) = tui_stepper_f32(ui, "row_height", cur_theme.row_height, 1.0, 18.0, 40.0, t) {
            mc.app.glaza_config.ui.row_height = Some(next);
            ui_changed = true;
        }
        ui.label(
            RichText::new("px file row height")
                .monospace()
                .size(11.0)
                .color(t.text_muted),
        );
    });

    if ui_changed {
        mc.app.apply_ui_config(mc.ctx, reload_font);
    }

    ui.add_space(6.0);
    ui.label(
        RichText::new("Tip: custom color overrides can also be placed in ~/.config/glaza/theme.toml.")
            .monospace()
            .size(11.0)
            .color(t.text_muted),
    );
}

#[expect(clippy::too_many_arguments)]
fn draw_keybindings_tab(
    mc: &mut ModalCtx<'_>,
    ui: &mut Ui,
    filter: &mut String,
    capturing: &mut Option<ActionId>,
    recorded: &mut Vec<String>,
    editor: &mut Option<ConfigEditorState>,
    custom_rule: &mut CustomRuleDraft,
    t: &UiTheme,
) {
    tui_section_header(ui, "Keymap Layers (Yazi keymap.toml + Glaza Overlay)", t);
    ui.horizontal(|ui| {
        ui.add(
            egui::TextEdit::singleline(filter)
                .desired_width(220.0)
                .font(FontId::monospace(11.5))
                .hint_text("Filter actions, commands, or keys…"),
        );
        let mut mode = mc.app.keymap.mode();
        egui::ComboBox::from_id_salt("keymap_mode_combo")
            .selected_text(RichText::new(match mode {
                KeymapMode::YaziPlus => "Yazi + GUI Extras (Cmd+Z, Split, QuickLook)",
                KeymapMode::StrictYazi => "Strict Yazi Defaults",
            }).monospace().size(11.5))
            .show_ui(ui, |ui| {
                ui.selectable_value(
                    &mut mode,
                    KeymapMode::YaziPlus,
                    "Yazi + GUI Extras (Cmd+Z, Split, QuickLook)",
                );
                ui.selectable_value(&mut mode, KeymapMode::StrictYazi, "Strict Yazi Defaults");
            });
        if mode != mc.app.keymap.mode() {
            mc.app.keymap.set_mode(mode, &mut mc.app.glaza_config);
        }
    });

    ui.horizontal(|ui| {
        ui.label(RichText::new("Legend:").monospace().size(10.5).color(t.text_muted));
        draw_pill(ui, "yazi/preset", t.elevated_bg, t.cyan);
        draw_pill(ui, "glaza overlay", t.elevated_bg, t.amber);
    });

    if let Some(cap_id) = *capturing {
        draw_capture_banner(mc, ui, cap_id, capturing, recorded, t);
    }

    draw_action_list(mc, ui, filter, capturing, recorded, custom_rule, t);

    ui.add_space(6.0);
    ui.horizontal(|ui| {
        if ui
            .button(RichText::new("Edit Glaza keymap.toml").monospace().size(11.5))
            .clicked()
        {
            let glaza_dir = mc
                .app
                .glaza_config
                .config_dir
                .clone()
                .or_else(discover_glaza_config_dir);
            let fallback = mc.app.keymap.glaza_keymap_toml();
            *editor = Some(if let Some(dir) = glaza_dir {
                open_file_editor(&dir.join("keymap.toml"), true, false, fallback)
            } else {
                read_only_viewer("~/.config/glaza/keymap.toml", fallback)
            });
        }
        if let Some(yazi_dir) = mc.app.yazi_base_config.config_dir.clone()
            && ui
                .button(RichText::new("Edit Yazi keymap.toml").monospace().size(11.5))
                .clicked()
        {
            *editor = Some(open_file_editor(
                &yazi_dir.join("keymap.toml"),
                true,
                false,
                starter_template("yazi_keymap.toml", mc),
            ));
        }
        if ui
            .button(RichText::new("View Effective keymap.toml").monospace().size(11.5))
            .clicked()
        {
            *editor = Some(read_only_viewer(
                "Effective Yazi + Glaza keymap.toml",
                mc.app.keymap.export_yazi_toml(),
            ));
        }
        if ui
            .button(RichText::new("Reset Glaza Keymap Overlay").monospace().size(11.5))
            .clicked()
        {
            mc.app.keymap.reset_all();
            mc.app
                .show_toast("Cleared Glaza keymap.toml overlay — using Yazi + preset", false);
        }
    });
}

fn draw_plugins_tab(
    mc: &mut ModalCtx<'_>,
    ui: &mut Ui,
    plugin_args: &mut String,
    t: &UiTheme,
) {
    tui_section_header(ui, "[plugins] Yazi Plugin Runtime & Bridges", t);
    ui.label(
        RichText::new(
            "Glaza mounts ~/.config/yazi/plugins/*.yazi and init.lua into the Yazi session and bridges previewers, spotters, and actions.",
        )
        .monospace()
        .size(11.0)
        .color(t.text_dim),
    );
    ui.add_space(4.0);

    let mut plugins_changed = false;
    let mut needs_restart = false;
    let plugins_cfg = mc.app.glaza_config.plugins.clone();

    if let Some(next) = tui_bool_row(
        ui,
        "plugins.enabled",
        "Mount ~/.config/yazi/plugins + init.lua + fetchers",
        plugins_cfg.enabled,
        !plugins_cfg.enabled,
        t,
    ) {
        mc.app.glaza_config.plugins.enabled = next;
        plugins_changed = true;
        needs_restart = true;
    }

    if let Some(next) = tui_bool_row(
        ui,
        "plugins.run_previewers",
        "Run matching installed .yazi previewers (M:peek)",
        plugins_cfg.run_previewers,
        !plugins_cfg.run_previewers,
        t,
    ) {
        mc.app.glaza_config.plugins.run_previewers = next;
        plugins_changed = true;
    }

    if let Some(next) = tui_bool_row(
        ui,
        "plugins.run_spotters",
        "Run matching installed .yazi spotters in Tab (M:spot)",
        plugins_cfg.run_spotters,
        !plugins_cfg.run_spotters,
        t,
    ) {
        mc.app.glaza_config.plugins.run_spotters = next;
        plugins_changed = true;
    }

    ui.horizontal(|ui| {
        draw_pill(
            ui,
            if mc.app.yazi_config.has_init_lua {
                "init.lua: FOUND"
            } else {
                "init.lua: ABSENT"
            },
            t.elevated_bg,
            if mc.app.yazi_config.has_init_lua {
                t.green
            } else {
                t.text_muted
            },
        );
        if ui
            .button(RichText::new("↻ Restart Yazi Session").monospace().size(11.5))
            .on_hover_text("Apply init.lua / fetcher / plugin enable changes in the background Yazi process")
            .clicked()
        {
            mc.app.restart_yazi_session(mc.ctx);
            mc.app.show_toast("Restarting Yazi session with updated plugins…", false);
        }
    });

    if let Some(err) = &mc.app.plugin_init_error {
        Frame::new()
            .fill(t.panel_bg)
            .stroke(Stroke::new(1.0, t.red))
            .corner_radius(CornerRadius::same(6))
            .inner_margin(Margin::same(8))
            .show(ui, |ui| {
                ui.label(
                    RichText::new(format!("init.lua runtime error: {err}"))
                        .monospace()
                        .size(11.0)
                        .color(t.red),
                );
            });
    }

    ui.add_space(8.0);
    draw_bundled_plugins_section(mc, ui, t);

    ui.add_space(8.0);
    tui_section_header(ui, "Installed Plugins (~/.config/yazi/plugins/*.yazi)", t);

    let installed = mc.app.yazi_config.installed_plugins.clone();
    if installed.is_empty() {
        ui.label(
            RichText::new("No plugins found in ~/.config/yazi/plugins/. Install via `ya pkg add <owner/repo>`.")
                .monospace()
                .size(11.0)
                .color(t.text_muted),
        );
    } else {
        ui.horizontal(|ui| {
            ui.label(RichText::new("Args:").monospace().size(11.0).color(t.text_muted));
            ui.add(
                egui::TextEdit::singleline(plugin_args)
                    .desired_width(280.0)
                    .font(FontId::monospace(11.0))
                    .hint_text("Optional args when clicking Run (e.g. -- --flag)"),
            );
        });

        let mut toggle_disable: Option<String> = None;
        let mut run_plugin_name: Option<String> = None;

        for plug in &installed {
            let enabled = mc.app.yazi_config.is_plugin_enabled(&plug.name);
            Frame::new()
                .fill(t.panel_bg)
                .stroke(Stroke::new(
                    1.0,
                    if enabled { t.border_strong } else { t.border },
                ))
                .corner_radius(CornerRadius::same(6))
                .inner_margin(Margin::symmetric(10, 7))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.vertical(|ui| {
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(&plug.name)
                                    .monospace()
                                    .size(12.0)
                                    .strong()
                                    .color(if enabled { t.text_bright } else { t.text_muted }),
                            );
                            if let Some(pkg) = &plug.package_use {
                                draw_pill(ui, pkg, t.elevated_bg, t.cyan);
                            } else {
                                draw_pill(ui, "local", t.elevated_bg, t.text_dim);
                            }
                            for cap in plug.capabilities() {
                                draw_pill(ui, cap, t.elevated_bg, t.accent);
                            }
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                ui.spacing_mut().item_spacing.x = 4.0;
                                let toggle_lbl = if enabled { "Disable" } else { "Enable" };
                                if ui.small_button(toggle_lbl).clicked() {
                                    toggle_disable = Some(plug.name.clone());
                                }
                                if plug.has_entry
                                    && enabled
                                    && ui.small_button("Run").clicked()
                                {
                                    run_plugin_name = Some(plug.name.clone());
                                }
                            });
                        });
                        if let Some(summary) = &plug.summary {
                            ui.label(
                                RichText::new(summary)
                                    .monospace()
                                    .size(10.5)
                                    .color(t.text_dim),
                            );
                        }
                    });
                });
        }

        if let Some(name) = toggle_disable {
            if let Some(pos) = mc
                .app
                .glaza_config
                .plugins
                .disabled
                .iter()
                .position(|d| d == &name)
            {
                mc.app.glaza_config.plugins.disabled.remove(pos);
            } else {
                mc.app.glaza_config.plugins.disabled.push(name);
                mc.app.glaza_config.plugins.disabled.sort();
            }
            plugins_changed = true;
            needs_restart = true;
        }
        if let Some(name) = run_plugin_name {
            let args = split_command_args(plugin_args);
            mc.app.run_yazi_plugin(&name, args, mc.ctx);
            mc.app.show_toast(format!("Executed plugin '{name}'"), false);
        }
    }

    if plugins_changed {
        mc.app.glaza_config.save_config_toml();
        mc.app.yazi_config = mc
            .app
            .yazi_base_config
            .merged_with_glaza(&mc.app.glaza_config);
        if needs_restart {
            mc.app.restart_yazi_session(mc.ctx);
        }
    }

    let plugin_cfg = &mc.app.yazi_config.plugin;
    if !plugin_cfg.fetchers.is_empty()
        || !plugin_cfg.previewers.is_empty()
        || !plugin_cfg.spotters.is_empty()
        || !plugin_cfg.preloaders.is_empty()
    {
        ui.add_space(8.0);
        tui_section_header(ui, "Configured [plugin] Rules (yazi.toml)", t);
        for (kind, rules) in [
            ("fetcher", &plugin_cfg.fetchers),
            ("previewer", &plugin_cfg.previewers),
            ("spotter", &plugin_cfg.spotters),
            ("preloader", &plugin_cfg.preloaders),
        ] {
            for r in rules {
                let pat = r
                    .url
                    .as_deref()
                    .or(r.name.as_deref())
                    .or(r.mime.as_deref())
                    .unwrap_or("*");
                ui.horizontal(|ui| {
                    draw_pill(ui, kind, t.elevated_bg, t.cyan);
                    ui.label(RichText::new(pat).monospace().size(11.0).color(t.text_dim));
                    ui.label(
                        RichText::new(format!("-> {}", r.run))
                            .monospace()
                            .size(11.0)
                            .color(t.amber),
                    );
                });
            }
        }
    }

    if let Some(lua_cmds) = mc
        .app
        .workspace
        .active_pane()
        .snapshot
        .as_ref()
        .map(|s| s.plugin_commands.clone())
        && !lua_cmds.is_empty()
    {
        ui.add_space(8.0);
        tui_section_header(ui, "Lua Commands (_G.glaza.register_command)", t);
        for cmd in &lua_cmds {
            ui.horizontal(|ui| {
                draw_pill(ui, "lua", t.elevated_bg, t.cyan);
                ui.label(
                    RichText::new(&cmd.name)
                        .monospace()
                        .size(11.5)
                        .strong()
                        .color(t.text_bright),
                );
                if !cmd.desc.is_empty() {
                    ui.label(
                        RichText::new(&cmd.desc)
                            .monospace()
                            .size(11.0)
                            .color(t.text_dim),
                    );
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.small_button("Run").clicked() {
                        mc.app.run_lua_command(&cmd.name, Vec::new(), mc.ctx);
                    }
                    ui.label(
                        RichText::new(format!("glaza:lua {}", cmd.name))
                            .monospace()
                            .size(10.5)
                            .color(t.text_muted),
                    );
                });
            });
        }
    }

    if !mc.app.yazi_config.plugin_deps.is_empty() || !mc.app.yazi_config.flavor_deps.is_empty() {
        ui.add_space(8.0);
        tui_section_header(ui, "Packages (package.toml)", t);
        for (kind, deps) in [
            ("plugin", &mc.app.yazi_config.plugin_deps),
            ("flavor", &mc.app.yazi_config.flavor_deps),
        ] {
            for dep in deps {
                ui.horizontal(|ui| {
                    draw_pill(ui, kind, t.elevated_bg, t.text_muted);
                    ui.label(
                        RichText::new(&dep.use_repo)
                            .monospace()
                            .size(11.0)
                            .color(t.text),
                    );
                    if let Some(rev) = &dep.rev {
                        ui.label(
                            RichText::new(format!("@{rev}"))
                                .monospace()
                                .size(10.5)
                                .color(t.text_muted),
                        );
                    }
                });
            }
        }
    }
}

fn draw_bundled_plugins_section(mc: &mut ModalCtx<'_>, ui: &mut Ui, t: &UiTheme) {
    tui_section_header(ui, "Third-Party Plugins (Discovered from Disk)", t);
    let yazi_dir = mc.app.yazi_base_config.config_dir.clone();
    let bundled = discover_bundled_plugins();
    let any_missing = yazi_dir.as_deref().is_some_and(|dir| {
        bundled
            .iter()
            .any(|p| !is_bundled_plugin_installed_in(dir, &p.name))
    });

    ui.horizontal(|ui| {
        ui.label(
            RichText::new("Discovered from third-party/yazi-plugins/*.yazi (no restart/rebuild needed for new plugins).")
                .monospace()
                .size(11.0)
                .color(t.text_dim),
        );
        if any_missing && ui.small_button("Install All").clicked() {
            match install_all_bundled_plugins(true) {
                Ok(reports) => {
                    mc.app.reload_all_configs(mc.ctx);
                    mc.app.restart_yazi_session(mc.ctx);
                    mc.app.show_toast(
                        format!("Installed {} third-party plugin(s)", reports.len()),
                        false,
                    );
                }
                Err(err) => mc.app.show_toast(err, true),
            }
        }
    });

    if bundled.is_empty() {
        ui.label(
            RichText::new("No plugins found in GLAZA_PLUGINS_DIR or third-party/yazi-plugins.")
                .monospace()
                .size(10.5)
                .color(t.text_dim),
        );
        return;
    }

    for plug in &bundled {
        let installed = yazi_dir
            .as_deref()
            .is_some_and(|dir| is_bundled_plugin_installed_in(dir, &plug.name));
        Frame::new()
            .fill(t.panel_bg)
            .stroke(Stroke::new(1.0, t.border))
            .corner_radius(CornerRadius::same(6))
            .inner_margin(Margin::symmetric(10, 7))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.vertical(|ui| {
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(&plug.name)
                                .monospace()
                                .size(12.0)
                                .strong()
                                .color(t.text_bright),
                        );
                        draw_pill(
                            ui,
                            if installed { "INSTALLED" } else { "AVAILABLE" },
                            t.elevated_bg,
                            if installed { t.green } else { t.accent },
                        );
                        if let Some(key) = plug.default_key_on.as_deref() {
                            draw_pill(ui, &format!("key: {key}"), t.elevated_bg, t.cyan);
                        }
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            let btn_lbl = if installed {
                                "Update & Reload"
                            } else {
                                "Install & Bind"
                            };
                            if ui.small_button(btn_lbl).clicked() {
                                match install_bundled_plugin(&plug.name, true) {
                                    Ok(rep) => {
                                        mc.app.reload_all_configs(mc.ctx);
                                        mc.app.restart_yazi_session(mc.ctx);
                                        let mut notes = Vec::new();
                                        if rep.updated_init_lua {
                                            notes.push("init.lua");
                                        }
                                        if rep.added_keymap {
                                            notes.push("keymap.toml");
                                        }
                                        let suffix = if notes.is_empty() {
                                            String::new()
                                        } else {
                                            format!(" (+ {})", notes.join(", "))
                                        };
                                        mc.app.show_toast(
                                            format!("Installed '{}'{suffix}", rep.plugin_name),
                                            false,
                                        );
                                    }
                                    Err(err) => mc.app.show_toast(err, true),
                                }
                            }
                        });
                    });
                    ui.label(
                        RichText::new(&plug.description)
                            .monospace()
                            .size(10.5)
                            .color(t.text_dim),
                    );
                });
            });
    }
}

fn draw_config_files_tab(
    mc: &mut ModalCtx<'_>,
    ui: &mut Ui,
    editor: &mut Option<ConfigEditorState>,
    t: &UiTheme,
) {
    tui_section_header(ui, "Layer 1: Yazi Base (editable directly or externally)", t);
    if let Some(yazi_dir) = mc.app.yazi_base_config.config_dir.clone() {
        for (name, is_dir, template_key, needs_restart) in [
            ("yazi.toml", false, "yazi.toml", true),
            ("keymap.toml", false, "yazi_keymap.toml", false),
            ("theme.toml", false, "yazi_theme.toml", false),
            ("init.lua", false, "init.lua", true),
            ("package.toml", false, "package.toml", true),
            ("plugins", true, "", false),
            ("flavors", true, "", false),
        ] {
            let tpl = (!is_dir).then(|| starter_template(template_key, mc));
            draw_path_row_common(
                mc,
                ui,
                &yazi_dir.join(name),
                is_dir,
                name.ends_with(".toml"),
                needs_restart,
                tpl,
                editor,
                t,
            );
        }
    } else {
        ui.label(
            RichText::new("Yazi config directory could not be resolved.")
                .monospace()
                .size(11.5)
                .color(t.text_muted),
        );
    }

    ui.add_space(10.0);
    tui_section_header(ui, "Layer 2: Glaza Overlay (TOML only, created on demand)", t);
    let glaza_dir = mc
        .app
        .glaza_config
        .config_dir
        .clone()
        .or_else(discover_glaza_config_dir);
    if let Some(dir) = glaza_dir {
        for (name, template, needs_restart) in [
            ("config.toml", mc.app.glaza_config.to_config_toml_string(), true),
            ("keymap.toml", mc.app.keymap.glaza_keymap_toml(), false),
            ("theme.toml", starter_template("glaza_theme.toml", mc), false),
        ] {
            let path = dir.join(name);
            draw_path_row_common(
                mc,
                ui,
                &path,
                false,
                true,
                needs_restart,
                Some(template),
                editor,
                t,
            );
        }
    }

    ui.add_space(10.0);
    ui.horizontal(|ui| {
        if ui
            .button(RichText::new("↻ Reload All Configs").monospace().size(11.5))
            .clicked()
        {
            mc.app.reload_all_configs(mc.ctx);
            mc.app.show_toast("Reloaded Yazi + Glaza configs", false);
        }
    });
}

#[expect(clippy::too_many_arguments)]
fn draw_path_row_common(
    mc: &mut ModalCtx<'_>,
    ui: &mut Ui,
    path: &Path,
    is_dir: bool,
    is_toml: bool,
    needs_session_restart: bool,
    template: Option<String>,
    editor: &mut Option<ConfigEditorState>,
    t: &UiTheme,
) {
    let exists = if is_dir { path.is_dir() } else { path.is_file() };
    let path_str = path.to_string_lossy().to_string();
    Frame::new()
        .fill(t.panel_bg)
        .stroke(Stroke::new(1.0, t.border))
        .corner_radius(CornerRadius::same(6))
        .inner_margin(Margin::symmetric(10, 6))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                let (badge, col) = if exists {
                    ("EXISTS", t.green)
                } else {
                    ("ABSENT", t.text_muted)
                };
                draw_pill(ui, badge, t.elevated_bg, col);
                ui.label(
                    RichText::new(&path_str)
                        .monospace()
                        .size(11.0)
                        .color(if exists { t.text } else { t.text_dim }),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    if exists
                        && ui.small_button("Reveal").clicked()
                        && let Err(e) = reveal_in_finder(&path_str)
                    {
                        mc.app.show_toast(format!("{e:#}"), true);
                    }
                    if exists
                        && ui.small_button("Open").clicked()
                        && let Err(e) = open_with_default(&path_str)
                    {
                        mc.app.show_toast(format!("{e:#}"), true);
                    }
                    if !is_dir {
                        let btn_lbl = if exists { "Edit" } else { "Create" };
                        if ui.small_button(btn_lbl).clicked() {
                            *editor = Some(open_file_editor(
                                path,
                                is_toml,
                                needs_session_restart,
                                template.unwrap_or_default(),
                            ));
                        }
                    }
                });
            });
        });
}

fn open_file_editor(
    path: &Path,
    is_toml: bool,
    needs_session_restart: bool,
    fallback: String,
) -> ConfigEditorState {
    let content = fs::read_to_string(path).unwrap_or(fallback);
    ConfigEditorState {
        title: path.to_string_lossy().into_owned(),
        path: Some(path.to_path_buf()),
        original: content.clone(),
        content,
        is_toml,
        needs_session_restart,
        error: None,
    }
}

fn read_only_viewer(title: &str, content: String) -> ConfigEditorState {
    ConfigEditorState {
        title: title.to_owned(),
        path: None,
        original: content.clone(),
        content,
        is_toml: true,
        needs_session_restart: false,
        error: None,
    }
}

fn starter_template(kind: &str, mc: &ModalCtx<'_>) -> String {
    match kind {
        "yazi.toml" => mc.app.yazi_base_config.to_runtime_yazi_toml(),
        "yazi_keymap.toml" => "# Yazi keymap.toml\n# https://yazi-rs.github.io/docs/configuration/keymap\n\n[mgr]\nprepend_keymap = [\n  # { on = \"e\", run = \"open\", desc = \"Open selected\" },\n]\n".to_owned(),
        "yazi_theme.toml" => "# Yazi theme.toml\n# https://yazi-rs.github.io/docs/configuration/theme\n\n[flavor]\n# dark = \"catppuccin-mocha\"\n".to_owned(),
        "init.lua" => "-- Yazi init.lua\n-- Executed on Yazi session startup\n".to_owned(),
        "package.toml" => "# Yazi package.toml (managed by `ya pkg`)\n\n[plugin]\ndeps = []\n\n[flavor]\ndeps = []\n".to_owned(),
        "glaza_theme.toml" => "# Glaza theme.toml color/font overrides\n# accent = \"#a0bfe5\"\n# mono_size = 12.5\n# row_height = 24.0\n".to_owned(),
        _ => String::new(),
    }
}

fn draw_config_editor(
    mc: &mut ModalCtx<'_>,
    ui: &mut Ui,
    editor_opt: &mut Option<ConfigEditorState>,
    inner_h: f32,
    t: &UiTheme,
) {
    let Some(ed) = editor_opt.as_mut() else {
        return;
    };
    let is_writable = ed.path.is_some();
    let is_dirty = is_writable && ed.content != ed.original;
    let mut save_requested = is_writable
        && ui.input(|i| (i.modifiers.command || i.modifiers.ctrl) && i.key_pressed(Key::S));
    let mut back_requested = false;

    ui.horizontal(|ui| {
        ui.label(
            RichText::new(&ed.title)
                .monospace()
                .size(11.5)
                .strong()
                .color(t.accent),
        );
        if is_dirty {
            draw_pill(ui, "MODIFIED", t.elevated_bg, t.amber);
        } else if !is_writable {
            draw_pill(ui, "READ-ONLY", t.elevated_bg, t.text_muted);
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 5.0;
            if ui.button("← Back").clicked() {
                back_requested = true;
            }
            if ui.button("Copy").clicked() {
                mc.ctx.copy_text(ed.content.clone());
                mc.app.show_toast("Copied to clipboard", false);
            }
            if is_writable && is_dirty && ui.button("Revert").clicked() {
                ed.content = ed.original.clone();
                ed.error = None;
            }
            if is_writable
                && ui
                    .add(
                        egui::Button::new(
                            RichText::new("Save & Reload (Cmd+S)")
                                .monospace()
                                .size(11.0)
                                .color(t.accent_ink),
                        )
                        .fill(t.accent)
                        .corner_radius(CornerRadius::same(4)),
                    )
                    .clicked()
            {
                save_requested = true;
            }
        });
    });

    if let Some(err) = &ed.error {
        Frame::new()
            .fill(t.panel_bg)
            .stroke(Stroke::new(1.0, t.red))
            .corner_radius(CornerRadius::same(5))
            .inner_margin(Margin::symmetric(8, 5))
            .show(ui, |ui| {
                ui.label(RichText::new(err).monospace().size(11.0).color(t.red));
            });
    }

    let editor_h = (inner_h - if ed.error.is_some() { 76.0 } else { 40.0 }).max(140.0);
    ScrollArea::vertical()
        .max_height(editor_h)
        .auto_shrink([false, false])
        .show(ui, |ui| {
            let mut ro_buf;
            let text_buf: &mut dyn egui::TextBuffer = if is_writable {
                &mut ed.content
            } else {
                ro_buf = ed.content.clone();
                &mut ro_buf
            };
            let resp = ui.add(
                egui::TextEdit::multiline(text_buf)
                    .desired_width(f32::INFINITY)
                    .desired_rows(22)
                    .font(FontId::monospace(12.0)),
            );
            if resp.changed() {
                ed.error = None;
            }
        });

    if save_requested && let Some(path) = ed.path.clone() {
        apply_config_editor_save(mc.app, mc.ctx, ed, &path);
    }

    if back_requested {
        *editor_opt = None;
    }
}

fn apply_config_editor_save(
    app: &mut crate::app::GlazaApp,
    ctx: &egui::Context,
    ed: &mut ConfigEditorState,
    path: &Path,
) {
    let validation = if ed.is_toml {
        validate_toml_str(&ed.content)
    } else {
        Ok(())
    };
    match validation {
        Ok(()) => {
            if let Some(parent) = path.parent()
                && let Err(e) = fs::create_dir_all(parent)
            {
                ed.error = Some(format!("Cannot create {}: {e}", parent.display()));
            } else if let Err(e) = fs::write(path, &ed.content) {
                ed.error = Some(format!("Cannot write {}: {e}", path.display()));
            } else {
                ed.original = ed.content.clone();
                ed.error = None;
                let restart = ed.needs_session_restart;
                app.reload_all_configs(ctx);
                if restart {
                    app.restart_yazi_session(ctx);
                }
                app.show_toast(
                    format!(
                        "Saved {} & reloaded config",
                        path.file_name().and_then(|s| s.to_str()).unwrap_or("file")
                    ),
                    false,
                );
            }
        }
        Err(err) => {
            ed.error = Some(format!("TOML syntax error: {err}"));
        }
    }
}

fn draw_capture_banner(
    mc: &mut ModalCtx<'_>,
    ui: &mut Ui,
    cap_id: ActionId,
    capturing: &mut Option<ActionId>,
    recorded: &mut Vec<String>,
    t: &UiTheme,
) {
    let events = mc.ctx.input(|i| i.events.clone());
    for (combo, _, _) in extract_combos_from_events(&events) {
        if combo == "Enter" && !recorded.is_empty() {
            mc.app.keymap.add_binding(cap_id, &recorded.join(" "));
            *capturing = None;
            recorded.clear();
            break;
        }
        if recorded.len() < 2 {
            recorded.push(combo);
            if recorded.len() == 2 {
                mc.app.keymap.add_binding(cap_id, &recorded.join(" "));
                *capturing = None;
                recorded.clear();
                break;
            }
        }
    }

    if let Some(cap_id_active) = *capturing {
        Frame::new()
            .fill(t.selected_row_bg)
            .stroke(Stroke::new(1.0, t.accent))
            .corner_radius(CornerRadius::same(6))
            .inner_margin(Margin::same(8))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    let seq_str = if recorded.is_empty() {
                        "Press key or 2-key chord…".to_owned()
                    } else {
                        format!(
                            "[ {} ] — press Enter to save or 2nd key",
                            recorded.join("  ")
                        )
                    };
                    ui.label(RichText::new(seq_str).monospace().color(t.text));
                    if !recorded.is_empty() && ui.button("Save").clicked() {
                        mc.app
                            .keymap
                            .add_binding(cap_id_active, &recorded.join(" "));
                        *capturing = None;
                        recorded.clear();
                    }
                    if ui.button("Cancel").clicked() {
                        *capturing = None;
                        recorded.clear();
                    }
                });
            });
    }
}

fn draw_action_list(
    mc: &mut ModalCtx<'_>,
    ui: &mut Ui,
    filter: &str,
    capturing: &mut Option<ActionId>,
    recorded: &mut Vec<String>,
    custom_rule: &mut CustomRuleDraft,
    t: &UiTheme,
) {
    let q = filter.trim().to_ascii_lowercase();
    ScrollArea::vertical().max_height(280.0).show(ui, |ui| {
        let mut cur_cat = "";
        for def in ACTION_DEFS {
            let combos = mc.app.keymap.get_bindings(def.id).to_vec();
            if !q.is_empty() {
                let matches = def.desc.to_ascii_lowercase().contains(&q)
                    || def
                        .yazi_run
                        .is_some_and(|r| r.to_ascii_lowercase().contains(&q))
                    || combos.iter().any(|c| c.to_ascii_lowercase().contains(&q));
                if !matches {
                    continue;
                }
            }
            if def.category != cur_cat {
                cur_cat = def.category;
                ui.add_space(5.0);
                ui.label(
                    RichText::new(cur_cat.to_uppercase())
                        .monospace()
                        .size(10.5)
                        .strong()
                        .color(t.text_muted),
                );
            }
            ui.horizontal(|ui| {
                ui.add_sized(
                    [210.0, 22.0],
                    egui::Label::new(RichText::new(def.desc).monospace().size(11.5).color(t.text)),
                );
                ui.horizontal_wrapped(|ui| {
                    if combos.is_empty() {
                        ui.label(
                            RichText::new("unbound")
                                .monospace()
                                .size(11.0)
                                .color(t.text_muted),
                        );
                    }
                    for c in combos {
                        let origin = mc.app.keymap.binding_origin(def.id, &c);
                        let key_color = match origin {
                            BindingOrigin::Glaza => t.amber,
                            BindingOrigin::Yazi => t.cyan,
                            BindingOrigin::Preset => t.accent,
                        };
                        Frame::new()
                            .fill(t.panel_bg)
                            .stroke(Stroke::new(1.0, t.border_strong))
                            .corner_radius(CornerRadius::same(4))
                            .inner_margin(Margin::symmetric(5, 2))
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.label(
                                        RichText::new(&c)
                                            .monospace()
                                            .size(11.0)
                                            .color(key_color),
                                    );
                                    if ui.small_button("×").clicked() {
                                        mc.app.keymap.remove_binding(def.id, &c);
                                    }
                                });
                            });
                    }
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui
                        .small_button("↺")
                        .on_hover_text("Reset Glaza overlay for this action")
                        .clicked()
                    {
                        mc.app.keymap.reset_action(def.id);
                    }
                    if ui.small_button("+ Bind").clicked() {
                        *capturing = Some(def.id);
                        recorded.clear();
                    }
                });
            });
        }
        let custom_snapshot: Vec<_> = mc.app.keymap.custom_bindings().to_vec();
        if !custom_snapshot.is_empty() {
            ui.add_space(6.0);
            ui.label(
                RichText::new("KEYMAP.TOML CUSTOM RULES")
                    .monospace()
                    .size(10.5)
                    .strong()
                    .color(t.cyan),
            );
            for custom in &custom_snapshot {
                let col = match custom.origin {
                    BindingOrigin::Glaza => t.amber,
                    _ => t.cyan,
                };
                ui.horizontal(|ui| {
                    ui.add_sized(
                        [210.0, 22.0],
                        egui::Label::new(
                            RichText::new(&custom.desc)
                                .monospace()
                                .size(11.5)
                                .color(t.text),
                        ),
                    );
                    Frame::new()
                        .fill(t.panel_bg)
                        .stroke(Stroke::new(1.0, t.border_strong))
                        .corner_radius(CornerRadius::same(4))
                        .inner_margin(Margin::symmetric(5, 2))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new(&custom.combo)
                                        .monospace()
                                        .size(11.0)
                                        .color(col),
                                );
                                if ui.small_button("×").clicked() {
                                    mc.app.keymap.remove_custom_binding(&custom.combo);
                                }
                            });
                        });
                    ui.label(
                        RichText::new(custom.runs.join("; "))
                            .monospace()
                            .size(11.0)
                            .color(t.text_dim),
                    );
                });
            }
        }
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            ui.add(
                egui::TextEdit::singleline(&mut custom_rule.key)
                    .desired_width(90.0)
                    .font(FontId::monospace(11.0))
                    .hint_text("Key (Space)"),
            );
            ui.add(
                egui::TextEdit::singleline(&mut custom_rule.run)
                    .desired_width(210.0)
                    .font(FontId::monospace(11.0))
                    .hint_text("Run (shell -- qlmanage -p %h)"),
            );
            ui.add(
                egui::TextEdit::singleline(&mut custom_rule.desc)
                    .desired_width(130.0)
                    .font(FontId::monospace(11.0))
                    .hint_text("Description"),
            );
            if ui
                .small_button("System Quick Look")
                .on_hover_text("Fill macOS qlmanage -p custom rule")
                .clicked()
            {
                custom_rule.run = "shell -- qlmanage -p %h".to_owned();
                if custom_rule.desc.trim().is_empty() {
                    custom_rule.desc = "System Quick Look (qlmanage)".to_owned();
                }
            }
            let can_add = !custom_rule.key.trim().is_empty() && !custom_rule.run.trim().is_empty();
            if ui.add_enabled(can_add, egui::Button::new("Add Rule")).clicked() {
                mc.app.keymap.add_custom_binding(
                    &custom_rule.key,
                    &custom_rule.run,
                    Some(&custom_rule.desc),
                );
                custom_rule.key.clear();
                custom_rule.run.clear();
                custom_rule.desc.clear();
            }
        });
    });
}

fn draw_terminal_statusline(ui: &mut Ui, total_w: f32, t: &UiTheme) {
    let frame_resp = Frame::new()
        .fill(t.panel_bg)
        .corner_radius(CornerRadius {
            nw: 0,
            ne: 0,
            sw: 10,
            se: 10,
        })
        .inner_margin(Margin::symmetric(12, 4))
        .show(ui, |ui| {
            ui.set_width((total_w - 24.0).max(200.0));
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                draw_pill(ui, "CONFIG", t.mode_normal_bg, t.mode_normal_fg);
                ui.label(
                    RichText::new(format!(
                        "Active: {}  ·  Base: ~/.config/yazi  ·  Overlay: ~/.config/glaza",
                        t.name
                    ))
                    .monospace()
                    .size(10.5)
                    .color(t.text_dim),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.label(
                        RichText::new("[1-5] Tab  ·  [Esc] Close")
                            .monospace()
                            .size(10.5)
                            .color(t.text_muted),
                    );
                });
            });
        });
    let rect = frame_resp.response.rect;
    ui.painter().line_segment(
        [
            Pos2::new(rect.left(), rect.top()),
            Pos2::new(rect.right(), rect.top()),
        ],
        Stroke::new(1.0, t.border),
    );
}

fn tui_section_header(ui: &mut Ui, title: &str, t: &UiTheme) {
    ui.horizontal(|ui| {
        ui.label(
            RichText::new(format!("── {title}"))
                .monospace()
                .size(11.5)
                .strong()
                .color(t.accent),
        );
    });
    ui.add_space(2.0);
}

fn tui_key_label(ui: &mut Ui, key: &str, overridden: bool, t: &UiTheme) {
    ui.add_sized(
        [156.0, 20.0],
        egui::Label::new(
            RichText::new(key)
                .monospace()
                .size(11.5)
                .color(if overridden { t.amber } else { t.cyan }),
        ),
    );
    draw_pill(
        ui,
        if overridden { "glaza" } else { "yazi" },
        t.elevated_bg,
        if overridden { t.amber } else { t.text_muted },
    );
}

fn tui_bool_row(
    ui: &mut Ui,
    key: &str,
    desc: &str,
    value: bool,
    overridden: bool,
    t: &UiTheme,
) -> Option<bool> {
    let mut toggled = None;
    ui.horizontal(|ui| {
        tui_key_label(ui, key, overridden, t);
        let box_txt = if value { "[x] true " } else { "[ ] false" };
        if ui
            .add(
                egui::Button::new(
                    RichText::new(box_txt)
                        .monospace()
                        .size(11.5)
                        .color(if value { t.green } else { t.text_dim }),
                )
                .fill(t.panel_bg)
                .stroke(Stroke::new(1.0, t.border))
                .corner_radius(CornerRadius::same(4)),
            )
            .clicked()
        {
            toggled = Some(!value);
        }
        ui.label(
            RichText::new(desc)
                .monospace()
                .size(11.0)
                .color(t.text_muted),
        );
    });
    toggled
}

fn tui_stepper_usize(
    ui: &mut Ui,
    _id: &str,
    val: usize,
    min: usize,
    max: usize,
    t: &UiTheme,
) -> Option<usize> {
    let mut next = None;
    if ui.small_button("−").clicked() && val > min {
        next = Some(val - 1);
    }
    ui.label(
        RichText::new(format!("{val}"))
            .monospace()
            .size(11.5)
            .strong()
            .color(t.text_bright),
    );
    if ui.small_button("+").clicked() && val < max {
        next = Some(val + 1);
    }
    next
}

fn tui_stepper_f32(
    ui: &mut Ui,
    _id: &str,
    val: f32,
    step: f32,
    min: f32,
    max: f32,
    t: &UiTheme,
) -> Option<f32> {
    let mut next = None;
    if ui.small_button("−").clicked() && val - step >= min - 0.01 {
        next = Some(((val - step) * 2.0).round() / 2.0);
    }
    ui.label(
        RichText::new(format!("{val:.1}"))
            .monospace()
            .size(11.5)
            .strong()
            .color(t.text_bright),
    );
    if ui.small_button("+").clicked() && val + step <= max + 0.01 {
        next = Some(((val + step) * 2.0).round() / 2.0);
    }
    next
}

#[cfg(test)]
mod tests {
    use super::apply_config_editor_save;
    use crate::{
        app::GlazaApp,
        state::{ConfigEditorState, CustomRuleDraft, ModalState, SettingsTab},
        ui::modals::draw_modals,
    };
    use eframe::egui::{self, Event, Key, Modifiers, RawInput, Rect, Vec2};
    use glaza_keymap::ActionId;
    use glaza_yazi_config::{GlazaConfig, YaziConfig};
    use std::{fs, path::PathBuf, sync::Arc};

    struct TestDir(PathBuf);
    impl TestDir {
        fn new(tag: &str) -> Self {
            static SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
            let n = SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            let path = std::env::temp_dir().join(format!(
                "glaza-settings-{tag}-{}-{n}",
                std::process::id()
            ));
            let _ = fs::remove_dir_all(&path);
            fs::create_dir_all(&path).unwrap();
            Self(path)
        }
        fn path(&self) -> &std::path::Path {
            &self.0
        }
    }
    impl Drop for TestDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn isolated_test_app(
        ctx: &egui::Context,
        yazi_toml: &str,
    ) -> (TestDir, PathBuf, PathBuf, GlazaApp) {
        let root = TestDir::new("ui");
        let yazi_dir = root.path().join("yazi");
        let glaza_dir = root.path().join("glaza");
        fs::create_dir_all(&yazi_dir).unwrap();
        fs::create_dir_all(&glaza_dir).unwrap();
        fs::write(yazi_dir.join("yazi.toml"), yazi_toml).unwrap();

        let runtime = Arc::new(
            tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .unwrap(),
        );
        let yazi_cfg = YaziConfig::load_from_dir(&yazi_dir);
        let glaza_cfg = GlazaConfig::load_from_dir(&glaza_dir);
        let app = GlazaApp::from_loaded(ctx, runtime, None, yazi_cfg, glaza_cfg);
        (root, yazi_dir, glaza_dir, app)
    }

    fn run_ui_frame(app: &mut GlazaApp, ctx: &egui::Context, events: Vec<Event>) {
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(1280.0, 820.0))),
            events,
            ..Default::default()
        };
        let mut output = ctx.run_ui(input, |ui| {
            draw_modals(app, ui.ctx());
        });
        output.textures_delta.clear();
    }

    #[test]
    fn settings_ui_renders_all_tabs_and_captures_quick_look_key_to_glaza_keymap() {
        let ctx = egui::Context::default();
        let (_root, _yazi_dir, glaza_dir, mut app) = isolated_test_app(&ctx, "[mgr]\nshow_hidden = false\n");

        // Render every Settings tab in real egui frames without panics.
        for tab in [
            SettingsTab::General,
            SettingsTab::Appearance,
            SettingsTab::Keybindings,
            SettingsTab::Plugins,
            SettingsTab::ConfigFiles,
        ] {
            app.modal = Some(ModalState::Settings {
                tab,
                filter: String::new(),
                capturing: None,
                recorded: Vec::new(),
                editor: None,
                plugin_args: String::new(),
                write_to_yazi: false,
                custom_rule: CustomRuleDraft::default(),
            });
            run_ui_frame(&mut app, &ctx, Vec::new());
            assert!(matches!(app.modal, Some(ModalState::Settings { .. })));
        }

        // Open Keybindings capture for ActionId::QuickLook and press Space -> persists `glaza:quick_look`.
        app.keymap.remove_binding(ActionId::SelectToggle, "Space");
        app.modal = Some(ModalState::Settings {
            tab: SettingsTab::Keybindings,
            filter: String::new(),
            capturing: Some(ActionId::QuickLook),
            recorded: Vec::new(),
            editor: None,
            plugin_args: String::new(),
            write_to_yazi: false,
            custom_rule: CustomRuleDraft::default(),
        });
        run_ui_frame(
            &mut app,
            &ctx,
            vec![Event::Key {
                key: Key::Space,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Modifiers::NONE,
            }],
        );
        // Second key/Enter finalizes single-key chord or click Save; send Enter to commit captured `[Space]`.
        run_ui_frame(
            &mut app,
            &ctx,
            vec![Event::Key {
                key: Key::Enter,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Modifiers::NONE,
            }],
        );

        let keymap_on_disk = fs::read_to_string(glaza_dir.join("keymap.toml")).unwrap();
        assert!(keymap_on_disk.contains("glaza:quick_look"));
        assert!(!keymap_on_disk.contains("qlmanage"));
        assert_eq!(
            app.keymap.match_step(&["Space".into()]).action,
            Some(ActionId::QuickLook)
        );
    }

    #[test]
    fn settings_config_changes_and_editor_saves_reflect_in_yazi_and_glaza_files() {
        let ctx = egui::Context::default();
        let initial_yazi = "# User Yazi comment\n[mgr]\nshow_hidden = false\nsort_by = \"natural\"\n";
        let (_root, yazi_dir, glaza_dir, mut app) = isolated_test_app(&ctx, initial_yazi);

        // 1. Direct write to yazi.toml preserves user comments and reloads effective config.
        app.apply_yazi_toml_key_live("mgr", "show_hidden", "true", &ctx);
        let yazi_after = fs::read_to_string(yazi_dir.join("yazi.toml")).unwrap();
        assert!(yazi_after.contains("# User Yazi comment"));
        assert!(yazi_after.contains("show_hidden = true"));
        assert!(app.yazi_config.mgr.show_hidden);
        assert!(!glaza_dir.join("config.toml").exists());

        // 2. Writing to Glaza overlay leaves yazi.toml untouched and persists ~/.config/glaza/config.toml.
        app.glaza_config.mgr.sort_by = Some("mtime".to_owned());
        app.glaza_config.plugins.disabled.push("git".to_owned());
        app.glaza_config.ui.quicklook_max_mb = Some(128);
        app.apply_mgr_overlay_live(&ctx);
        let glaza_cfg_on_disk = fs::read_to_string(glaza_dir.join("config.toml")).unwrap();
        assert!(glaza_cfg_on_disk.contains("sort_by = \"mtime\""));
        assert!(glaza_cfg_on_disk.contains("\"git\""));
        assert!(glaza_cfg_on_disk.contains("quicklook_max_mb = 128"));
        assert_eq!(app.yazi_config.mgr.sort_by, "mtime");
        assert!(!app.yazi_config.is_plugin_enabled("git"));
        let reloaded_cfg = GlazaConfig::load_from_dir(&glaza_dir);
        assert_eq!(reloaded_cfg.ui.effective_quicklook_max_mb(), 128);
        assert!(!fs::read_to_string(yazi_dir.join("yazi.toml")).unwrap().contains("mtime"));

        // 3. Inline ConfigEditor validation rejects broken TOML without touching disk, then saves valid custom qlmanage rule.
        let keymap_path = glaza_dir.join("keymap.toml");
        let mut ed = ConfigEditorState {
            title: "Glaza keymap.toml".to_owned(),
            path: Some(keymap_path.clone()),
            content: "[[mgr.prepend_keymap]\nbroken = [".to_owned(),
            original: String::new(),
            is_toml: true,
            needs_session_restart: false,
            error: None,
        };
        apply_config_editor_save(&mut app, &ctx, &mut ed, &keymap_path);
        assert!(ed.error.is_some());
        assert!(!keymap_path.exists());

        ed.content = "[[mgr.prepend_keymap]]\non = \"<C-Space>\"\nrun = \"shell -- qlmanage -p %h\"\ndesc = \"System Quick Look\"\n".to_owned();
        apply_config_editor_save(&mut app, &ctx, &mut ed, &keymap_path);
        assert_eq!(ed.error, None);
        assert!(keymap_path.is_file());
        assert_eq!(
            app.keymap.match_step(&["Ctrl+Space".into()]).custom_runs,
            Some(vec!["shell -- qlmanage -p %h".into()])
        );
    }
}
