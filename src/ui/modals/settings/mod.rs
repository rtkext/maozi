mod appearance;
mod config_files;
mod general;
mod keybindings;
mod plugins;
mod toolbar;
mod widgets;

use super::ModalCtx;
use crate::{
    state::{ConfigEditorState, CustomRuleDraft, SettingsTab},
    ui::{theme_bridge::UiTheme, widgets::draw_pill},
};
use eframe::egui::{
    self, Align, Color32, CornerRadius, Frame, Layout, Margin, Pos2, RichText, ScrollArea, Sense,
    Stroke, Ui, Vec2,
};
use glaza_keymap::ActionId;

/// Renders the terminal-styled configuration modal (`Cmd+,` / `F1` / gear button).
#[expect(clippy::too_many_arguments)]
pub(in crate::ui::modals) fn draw_settings(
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
            ui.style_mut().interaction.selectable_labels = false;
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
                    (SettingsTab::Toolbar, "3", "Toolbar", "items & SVG icons"),
                    (SettingsTab::Keybindings, "4", "Keybindings", "keymap.toml"),
                    (SettingsTab::Plugins, "5", "Plugins", "init.lua / .yazi"),
                    (SettingsTab::ConfigFiles, "6", "Config Files", "yazi + glaza"),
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
                    config_files::draw_config_editor(mc, ui, editor, inner_h, t);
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
                                    general::draw_general_tab(mc, ui, write_to_yazi, editor, t);
                                }
                                SettingsTab::Appearance => {
                                    appearance::draw_appearance_tab(mc, ui, t);
                                }
                                SettingsTab::Toolbar => {
                                    toolbar::draw_toolbar_tab(mc, ui, t);
                                }
                                SettingsTab::Keybindings => {
                                    keybindings::draw_keybindings_tab(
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
                                    plugins::draw_plugins_tab(mc, ui, plugin_args, t);
                                }
                                SettingsTab::ConfigFiles => {
                                    config_files::draw_config_files_tab(mc, ui, editor, t);
                                }
                            }
                        });
                    });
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
            ui.style_mut().interaction.selectable_labels = false;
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

#[cfg(test)]
mod tests {
    use super::config_files::apply_config_editor_save;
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
            SettingsTab::Toolbar,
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
        app.glaza_config.ui.terminal_app = Some("Ghostty".to_owned());
        app.apply_mgr_overlay_live(&ctx);
        let glaza_cfg_on_disk = fs::read_to_string(glaza_dir.join("config.toml")).unwrap();
        assert!(glaza_cfg_on_disk.contains("sort_by = \"mtime\""));
        assert!(glaza_cfg_on_disk.contains("\"git\""));
        assert!(glaza_cfg_on_disk.contains("quicklook_max_mb = 128"));
        assert!(glaza_cfg_on_disk.contains("terminal_app = \"Ghostty\""));
        assert_eq!(app.yazi_config.mgr.sort_by, "mtime");
        assert!(!app.yazi_config.is_plugin_enabled("git"));
        let reloaded_cfg = GlazaConfig::load_from_dir(&glaza_dir);
        assert_eq!(reloaded_cfg.ui.effective_quicklook_max_mb(), 128);
        assert_eq!(reloaded_cfg.ui.effective_terminal_app(), "Ghostty");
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

    #[test]
    fn settings_font_selector_validates_input_and_preserves_multiword_draft() {
        let ctx = egui::Context::default();
        let (_root, _yazi_dir, glaza_dir, mut app) = isolated_test_app(&ctx, "");

        // Opening Appearance tab preserves spaces in `font_draft` across frames (multi-word font typing).
        app.modal = Some(ModalState::Settings {
            tab: SettingsTab::Appearance,
            filter: String::new(),
            capturing: None,
            recorded: Vec::new(),
            editor: None,
            plugin_args: String::new(),
            write_to_yazi: false,
            custom_rule: CustomRuleDraft::default(),
        });
        app.font_draft = "JetBrains ".to_owned();
        run_ui_frame(&mut app, &ctx, Vec::new());
        assert_eq!(app.font_draft, "JetBrains ");
        assert_eq!(app.glaza_config.ui.font_family, None);

        // Invalid font input must fail validation, populate `font_error`, and never persist to config.toml.
        let bad = app.apply_validated_font("NoSuchFontFamilyXYZ999", &ctx);
        assert!(bad.is_err());
        assert!(app.font_error.is_some());
        assert_eq!(app.glaza_config.ui.font_family, None);
        assert!(!glaza_dir.join("config.toml").exists());

        // Real system font validates, renders through egui cleanly, clears `font_error`, and persists.
        if cfg!(target_os = "macos") {
            assert!(app.apply_validated_font("Menlo", &ctx).is_ok());
            assert_eq!(app.font_error, None);
            assert_eq!(app.glaza_config.ui.font_family.as_deref(), Some("Menlo"));
            let reloaded = GlazaConfig::load_from_dir(&glaza_dir);
            assert_eq!(reloaded.ui.font_family.as_deref(), Some("Menlo"));
            run_ui_frame(&mut app, &ctx, Vec::new());

            // Empty string / Default resets back cleanly.
            assert!(app.apply_validated_font("", &ctx).is_ok());
            assert_eq!(app.glaza_config.ui.font_family, None);
            assert_eq!(app.font_draft, "");
            run_ui_frame(&mut app, &ctx, Vec::new());
        }
    }

    #[test]
    fn toolbar_renders_all_styles_and_custom_item_layouts() {
        use glaza_yazi_config::{TOOLBAR_ITEM_CATALOG, ToolbarConfig, ToolbarStyle, compact_icon_preset};
        let ctx = egui::Context::default();
        let (_root, _yazi_dir, glaza_dir, mut app) = isolated_test_app(&ctx, "");

        let configs = [
            ToolbarConfig::default(),
            compact_icon_preset(),
            ToolbarConfig {
                style: ToolbarStyle::TextOnly,
                items: TOOLBAR_ITEM_CATALOG.iter().map(|d| d.id).collect(),
            },
            ToolbarConfig {
                style: ToolbarStyle::IconsOnly,
                items: vec![
                    glaza_yazi_config::ToolbarItemId::Create,
                    glaza_yazi_config::ToolbarItemId::Spacer,
                    glaza_yazi_config::ToolbarItemId::Settings,
                ],
            },
        ];

        for cfg in configs {
            app.glaza_config.toolbar = cfg.clone();
            app.glaza_config.save_config_toml();
            let input = RawInput {
                screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(1400.0, 900.0))),
                ..Default::default()
            };
            let mut out = ctx.run_ui(input, |ui| {
                crate::ui::toolbar::draw_toolbar(&mut app, ui);
            });
            out.textures_delta.clear();
        }

        let persisted = GlazaConfig::load_from_dir(&glaza_dir);
        assert_eq!(persisted.toolbar.style, ToolbarStyle::IconsOnly);
        assert_eq!(persisted.toolbar.items.len(), 3);
    }
}
