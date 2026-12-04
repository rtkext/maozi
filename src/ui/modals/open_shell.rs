use super::ModalCtx;
use eframe::egui::{self, FontId, Key, RichText, ScrollArea, Ui};
use glaza_platform::{open_shell_in_terminal, open_with_application, open_with_default};
use glaza_yazi_config::{OpenerRule, expand_yazi_command};
use std::path::{Path, PathBuf};

/// Renders the "Open With…" modal with default app, Yazi `[opener]` rules, macOS apps, and custom command.
pub(super) fn draw_open_with(
    mc: &mut ModalCtx<'_>,
    ui: &mut Ui,
    path: &str,
    openers: &[(String, OpenerRule)],
    apps: &[(String, PathBuf)],
    custom_cmd: &mut String,
    focus_requested: &mut bool,
) {
    let t = mc.theme;
    ui.label(
        RichText::new("Default app, Yazi [opener] rules, or registered macOS apps:")
            .color(t.text_dim),
    );
    ui.add_space(4.0);
    ScrollArea::vertical().max_height(280.0).show(ui, |ui| {
        if ui
            .selectable_label(
                false,
                RichText::new("★ System Default Application")
                    .strong()
                    .color(t.accent),
            )
            .clicked()
        {
            if let Err(e) = open_with_default(path) {
                mc.app.show_toast(format!("{e:#}"), true);
            }
            *mc.close_win = true;
        }
        if !openers.is_empty() {
            ui.add_space(4.0);
            ui.label(
                RichText::new("YAZI [OPENER] RULES")
                    .size(11.0)
                    .strong()
                    .color(t.text_muted),
            );
            for (group, rule) in openers.iter() {
                let lbl = format!("[{group}] {}", rule.label());
                if ui
                    .selectable_label(false, RichText::new(lbl).monospace().size(12.0).color(t.cyan))
                    .clicked()
                {
                    let cwd = mc.app.workspace.panes[mc.pane_id]
                        .snapshot
                        .as_ref()
                        .map(|s| s.cwd.clone())
                        .unwrap_or_else(|| "/".into());
                    let selected = mc.app.workspace.affected_targets(mc.pane_id);
                    let expanded = expand_yazi_command(&rule.run, Some(path), &selected, &cwd);
                    if rule.block {
                        let term = mc.app.glaza_config.ui.effective_terminal_app();
                        let _ = open_shell_in_terminal(&expanded, Path::new(&cwd), Some(term));
                    } else {
                        mc.app.spawn_shell_task(expanded, false, mc.ctx);
                    }
                    *mc.close_win = true;
                }
            }
        }
        if !apps.is_empty() {
            ui.add_space(4.0);
            ui.label(
                RichText::new("APPLICATIONS")
                    .size(11.0)
                    .strong()
                    .color(t.text_muted),
            );
            for (app_name, app_path) in apps.iter() {
                if ui
                    .selectable_label(
                        false,
                        RichText::new(format!("{app_name}  ({})", app_path.display()))
                            .size(12.0)
                            .color(t.text),
                    )
                    .clicked()
                {
                    if let Err(e) = open_with_application(path, app_path) {
                        mc.app.show_toast(format!("{e:#}"), true);
                    }
                    *mc.close_win = true;
                }
            }
        }
    });
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        let resp = ui.add(
            egui::TextEdit::singleline(custom_cmd)
                .desired_width(300.0)
                .hint_text("Custom command (%h = file)…")
                .font(FontId::monospace(12.0)),
        );
        if *focus_requested {
            resp.request_focus();
            *focus_requested = false;
        }
        let enter = resp.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
        if (ui.button("Run").clicked() || enter) && !custom_cmd.trim().is_empty() {
            let cwd = mc.app.workspace.panes[mc.pane_id]
                .snapshot
                .as_ref()
                .map(|s| s.cwd.clone())
                .unwrap_or_else(|| "/".into());
            let selected = mc.app.workspace.affected_targets(mc.pane_id);
            let expanded = expand_yazi_command(custom_cmd, Some(path), &selected, &cwd);
            mc.app.spawn_shell_task(expanded, false, mc.ctx);
            *mc.close_win = true;
        }
    });
}

/// Renders the background/interactive shell command modal (`:` and `;`).
#[expect(clippy::too_many_arguments)]
pub(super) fn draw_shell(
    mc: &mut ModalCtx<'_>,
    ui: &mut Ui,
    cmd: &mut String,
    interactive: bool,
    running: &mut bool,
    exit_code: &mut Option<i32>,
    output: &mut Option<String>,
    focus_requested: &mut bool,
) {
    let t = mc.theme;
    ui.label(
        RichText::new("Placeholders: %h = hovered file, %s = selected files, %d = current directory")
            .color(t.text_dim),
    );
    ui.horizontal(|ui| {
        let resp = ui.add(
            egui::TextEdit::singleline(cmd)
                .desired_width(420.0)
                .hint_text("e.g. ls -la or code %h")
                .font(FontId::monospace(12.5)),
        );
        if *focus_requested {
            resp.request_focus();
            *focus_requested = false;
        }
        let enter = resp.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
        if (ui.add_enabled(!*running, egui::Button::new("Run")).clicked() || enter)
            && !cmd.trim().is_empty()
        {
            if interactive {
                *running = true;
                *exit_code = None;
                *output = None;
                mc.app.spawn_shell_task(cmd.clone(), true, mc.ctx);
            } else {
                mc.app.spawn_shell_task(cmd.clone(), false, mc.ctx);
                *mc.close_win = true;
            }
        }
        let term_name = mc
            .app
            .glaza_config
            .ui
            .effective_terminal_app()
            .to_owned();
        if ui
            .button(&term_name)
            .on_hover_text(format!("Launch command in {term_name}"))
            .clicked()
            && !cmd.trim().is_empty()
        {
            let cwd = mc.app.workspace.panes[mc.pane_id]
                .snapshot
                .as_ref()
                .map(|s| s.cwd.clone())
                .unwrap_or_else(|| "/".into());
            let hovered = mc.app.workspace.panes[mc.pane_id]
                .hovered_entry()
                .map(|e| e.path.clone());
            let selected = mc.app.workspace.affected_targets(mc.pane_id);
            let expanded = expand_yazi_command(cmd, hovered.as_deref(), &selected, &cwd);
            if let Err(e) = open_shell_in_terminal(&expanded, Path::new(&cwd), Some(&term_name)) {
                mc.app.show_toast(format!("{e:#}"), true);
            }
            *mc.close_win = true;
        }
    });
    if *running {
        ui.label(RichText::new("Running command…").monospace().color(t.amber));
    }
    if let Some(code) = exit_code {
        let col = if *code == 0 { t.green } else { t.red };
        ui.label(
            RichText::new(format!("Exited with status {code}"))
                .monospace()
                .color(col),
        );
    }
    if let Some(out) = output {
        let mut text = out.clone();
        ScrollArea::vertical().max_height(260.0).show(ui, |ui| {
            ui.add(
                egui::TextEdit::multiline(&mut text)
                    .desired_width(f32::INFINITY)
                    .font(FontId::monospace(12.0)),
            );
        });
    }
}
