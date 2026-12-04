use super::{ModalCtx, widgets::tui_section_header};
use crate::{
    app::GlazaApp,
    state::ConfigEditorState,
    ui::{theme_bridge::UiTheme, widgets::draw_pill},
};
use eframe::egui::{self, Align, CornerRadius, FontId, Frame, Key, Layout, Margin, RichText, ScrollArea, Stroke, Ui};
use glaza_platform::{open_with_default, reveal_in_finder};
use glaza_yazi_config::{discover_glaza_config_dir, validate_toml_str};
use std::{fs, path::Path};

pub(super) fn draw_config_files_tab(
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

pub(super) fn open_file_editor(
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

pub(super) fn read_only_viewer(title: &str, content: String) -> ConfigEditorState {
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

pub(super) fn starter_template(kind: &str, mc: &ModalCtx<'_>) -> String {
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

pub(super) fn draw_config_editor(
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

pub(super) fn apply_config_editor_save(
    app: &mut GlazaApp,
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
