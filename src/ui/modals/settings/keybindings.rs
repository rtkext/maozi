use super::{
    ModalCtx,
    config_files::{open_file_editor, read_only_viewer, starter_template},
    widgets::tui_section_header,
};
use crate::{
    app::extract_combos_from_events,
    state::{ConfigEditorState, CustomRuleDraft},
    ui::{theme_bridge::UiTheme, widgets::draw_pill},
};
use eframe::egui::{
    self, Align, CornerRadius, FontId, Frame, Layout, Margin, RichText, ScrollArea, Stroke, Ui,
};
use maozi_keymap::{ACTION_DEFS, ActionId, BindingOrigin, KeymapMode};
use maozi_yazi_config::discover_maozi_config_dir;

#[expect(clippy::too_many_arguments)]
pub(super) fn draw_keybindings_tab(
    mc: &mut ModalCtx<'_>,
    ui: &mut Ui,
    filter: &mut String,
    capturing: &mut Option<ActionId>,
    recorded: &mut Vec<String>,
    editor: &mut Option<ConfigEditorState>,
    custom_rule: &mut CustomRuleDraft,
    t: &UiTheme,
) {
    tui_section_header(ui, "Keymap Layers (Yazi keymap.toml + Maozi Overlay)", t);
    ui.horizontal(|ui| {
        ui.add(
            egui::TextEdit::singleline(filter)
                .desired_width(220.0)
                .font(FontId::monospace(11.5))
                .hint_text("Filter actions, commands, or keys…"),
        );
        let mut mode = mc.app.keymap.mode();
        egui::ComboBox::from_id_salt("keymap_mode_combo")
            .selected_text(
                RichText::new(match mode {
                    KeymapMode::YaziPlus => "Yazi + GUI Extras (Cmd+Z, Split, QuickLook)",
                    KeymapMode::StrictYazi => "Strict Yazi Defaults",
                })
                .monospace()
                .size(11.5),
            )
            .show_ui(ui, |ui| {
                ui.selectable_value(
                    &mut mode,
                    KeymapMode::YaziPlus,
                    "Yazi + GUI Extras (Cmd+Z, Split, QuickLook)",
                );
                ui.selectable_value(&mut mode, KeymapMode::StrictYazi, "Strict Yazi Defaults");
            });
        if mode != mc.app.keymap.mode() {
            mc.app.keymap.set_mode(mode, &mut mc.app.maozi_config);
        }
    });

    ui.horizontal(|ui| {
        ui.label(RichText::new("Legend:").monospace().size(10.5).color(t.text_muted));
        draw_pill(ui, "yazi/preset", t.elevated_bg, t.cyan);
        draw_pill(ui, "maozi overlay", t.elevated_bg, t.amber);
    });

    if let Some(cap_id) = *capturing {
        draw_capture_banner(mc, ui, cap_id, capturing, recorded, t);
    }

    draw_action_list(mc, ui, filter, capturing, recorded, custom_rule, t);

    ui.add_space(6.0);
    ui.horizontal(|ui| {
        if ui
            .button(RichText::new("Edit Maozi keymap.toml").monospace().size(11.5))
            .clicked()
        {
            let maozi_dir = mc
                .app
                .maozi_config
                .config_dir
                .clone()
                .or_else(discover_maozi_config_dir);
            let fallback = mc.app.keymap.maozi_keymap_toml();
            *editor = Some(if let Some(dir) = maozi_dir {
                open_file_editor(&dir.join("keymap.toml"), true, false, fallback)
            } else {
                read_only_viewer("~/.config/maozi/keymap.toml", fallback)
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
                "Effective Yazi + Maozi keymap.toml",
                mc.app.keymap.export_yazi_toml(),
            ));
        }
        if ui
            .button(RichText::new("Reset Maozi Keymap Overlay").monospace().size(11.5))
            .clicked()
        {
            mc.app.keymap.reset_all();
            mc.app
                .show_toast("Cleared Maozi keymap.toml overlay — using Yazi + preset", false);
        }
    });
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
                            BindingOrigin::Maozi => t.amber,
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
                        .on_hover_text("Reset Maozi overlay for this action")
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
                    BindingOrigin::Maozi => t.amber,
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
            let run_hint = if cfg!(target_os = "macos") {
                "Run (shell -- qlmanage -p %h)"
            } else {
                "Run (plugin ... / shell -- ...)"
            };
            ui.add(
                egui::TextEdit::singleline(&mut custom_rule.run)
                    .desired_width(210.0)
                    .font(FontId::monospace(11.0))
                    .hint_text(run_hint),
            );
            ui.add(
                egui::TextEdit::singleline(&mut custom_rule.desc)
                    .desired_width(130.0)
                    .font(FontId::monospace(11.0))
                    .hint_text("Description"),
            );
            if cfg!(target_os = "macos")
                && ui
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
