use super::{
    ModalCtx,
    widgets::{tui_bool_row, tui_key_label, tui_section_header},
};
use crate::ui::{theme_bridge::UiTheme, widgets::draw_pill};
use eframe::egui::{self, Align, CornerRadius, FontId, Frame, Layout, Margin, RichText, Stroke, Ui};
use maozi_yazi_config::{
    NativeTrashBackend, discover_bundled_plugins, install_all_bundled_plugins,
    install_bundled_plugin, is_bundled_plugin_installed_in, split_command_args,
};

pub(super) fn draw_plugins_tab(
    mc: &mut ModalCtx<'_>,
    ui: &mut Ui,
    plugin_args: &mut String,
    t: &UiTheme,
) {
    tui_section_header(ui, "[plugins] Yazi Plugin Runtime & Bridges", t);
    ui.label(
        RichText::new(
            "Maozi mounts ~/.config/yazi/plugins/*.yazi and init.lua into the Yazi session and bridges previewers, spotters, and actions.",
        )
        .monospace()
        .size(11.0)
        .color(t.text_dim),
    );
    ui.add_space(4.0);

    let mut plugins_changed = false;
    let mut needs_restart = false;
    let plugins_cfg = mc.app.maozi_config.plugins.clone();

    if let Some(next) = tui_bool_row(
        ui,
        "plugins.enabled",
        "Mount ~/.config/yazi/plugins + init.lua + fetchers",
        plugins_cfg.enabled,
        !plugins_cfg.enabled,
        t,
    ) {
        mc.app.maozi_config.plugins.enabled = next;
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
        mc.app.maozi_config.plugins.run_previewers = next;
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
        mc.app.maozi_config.plugins.run_spotters = next;
        plugins_changed = true;
    }

    let cur_trash = mc.app.maozi_config.plugins.native_trash;
    ui.horizontal(|ui| {
        tui_key_label(ui, "plugins.native_trash", !cur_trash.is_off(), t);
        for (mode, label, tip) in [
            (
                NativeTrashBackend::Off,
                "Off (Yazi)",
                "Use Yazi's built-in remove unless a keybinding explicitly invokes native-trash",
            ),
            (
                NativeTrashBackend::Auto,
                "OS Trash",
                "Route GUI Trash actions through native-trash.yazi (/usr/bin/trash on macOS, gio trash on Linux)",
            ),
            (
                NativeTrashBackend::Finder,
                "macOS Finder",
                "Route GUI Trash actions via Finder AppleScript (preserves Finder Put Back & sound)",
            ),
        ] {
            let active = cur_trash == mode;
            if ui
                .add(
                    egui::Button::new(
                        RichText::new(label)
                            .monospace()
                            .size(10.5)
                            .color(if active { t.accent } else { t.text_dim }),
                    )
                    .fill(t.panel_bg)
                    .stroke(Stroke::new(1.0, if active { t.accent } else { t.border })),
                )
                .on_hover_text(tip)
                .clicked()
                && !active
            {
                mc.app.maozi_config.plugins.native_trash = mode;
                plugins_changed = true;
                if !mode.is_off() {
                    let needs_install = mc
                        .app
                        .yazi_base_config
                        .config_dir
                        .as_deref()
                        .is_some_and(|d| !is_bundled_plugin_installed_in(d, "native-trash"));
                    if needs_install {
                        match install_bundled_plugin("native-trash", false) {
                            Ok(_) => {
                                mc.app.reload_all_configs(mc.ctx);
                                needs_restart = true;
                            }
                            Err(err) => mc.app.show_toast(err, true),
                        }
                    }
                }
            }
        }
    });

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
                .maozi_config
                .plugins
                .disabled
                .iter()
                .position(|d| d == &name)
            {
                mc.app.maozi_config.plugins.disabled.remove(pos);
            } else {
                mc.app.maozi_config.plugins.disabled.push(name);
                mc.app.maozi_config.plugins.disabled.sort();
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
        mc.app.maozi_config.save_config_toml();
        mc.app.yazi_config = mc
            .app
            .yazi_base_config
            .merged_with_maozi(&mc.app.maozi_config);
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
        tui_section_header(ui, "Lua Commands (_G.maozi.register_command)", t);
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
                        RichText::new(format!("maozi:lua {}", cmd.name))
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
                    if reports.iter().any(|r| r.plugin_name == "native-trash")
                        && mc.app.maozi_config.plugins.native_trash.is_off()
                    {
                        mc.app.maozi_config.plugins.native_trash = NativeTrashBackend::Auto;
                        mc.app.maozi_config.save_config_toml();
                    }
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
            RichText::new("No plugins found in MAOZI_PLUGINS_DIR or third-party/yazi-plugins.")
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
                                        if rep.plugin_name == "native-trash"
                                            && mc.app.maozi_config.plugins.native_trash.is_off()
                                        {
                                            mc.app.maozi_config.plugins.native_trash =
                                                NativeTrashBackend::Auto;
                                            mc.app.maozi_config.save_config_toml();
                                        }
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
