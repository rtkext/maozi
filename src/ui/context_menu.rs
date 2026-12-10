use crate::{
    app::MaoziApp,
    state::{ModalState, SplitMode},
};
use eframe::egui::{self, Frame, RichText, Stroke};
use maozi_keymap::ActionId;
use maozi_platform::{is_archive_path, open_with_default, reveal_in_finder};
use std::path::Path;

/// Renders the right-click context menu popup for an entry or empty pane space.
pub(crate) fn draw_context_menu(app: &mut MaoziApp, ctx: &egui::Context) {
    let Some(target) = app.context_target.clone() else {
        return;
    };
    let t = app.ui_theme.clone();
    let popup_id = egui::Id::unique("maozi_ctx_menu");
    let mut close_menu = false;
    let pane_id = target.pane_id;
    let has_yanked = app.workspace.panes[pane_id]
        .snapshot
        .as_ref()
        .is_some_and(|s| !s.yanked.paths.is_empty());

    let area_resp = egui::Area::new(popup_id)
        .order(egui::Order::Foreground)
        .fixed_pos(target.pos)
        .show(ctx, |ui| {
            Frame::popup(ui.style())
                .fill(t.elevated_bg)
                .stroke(Stroke::new(1.0, t.border_strong))
                .show(ui, |ui| {
                    ui.set_min_width(210.0);
                    if let Some(entry) = &target.entry {
                        let is_archive = !entry.dir && is_archive_path(Path::new(&entry.path));
                        let open_label = if entry.dir {
                            "Open Folder"
                        } else if is_archive {
                            "Extract Here"
                        } else {
                            "Open with Default App"
                        };
                        if ui.button(open_label).clicked() {
                            app.activate_entry(entry, pane_id, ctx);
                            close_menu = true;
                        }
                        if is_archive && ui.button("Open with Default App").clicked() {
                            if let Err(e) = open_with_default(&entry.path) {
                                app.show_toast(format!("{e:#}"), true);
                            }
                            close_menu = true;
                        }
                        if ui.button("Open With… (O)").clicked() {
                            app.open_with_modal(entry);
                            close_menu = true;
                        }
                        if ui.button("Quick Look (Shift+Space)").clicked() {
                            app.trigger_quick_look(ctx);
                            close_menu = true;
                        }
                        if ui.button("Inspect / Spot (Tab)").clicked() {
                            app.open_spot_modal(entry, ctx);
                            close_menu = true;
                        }
                        if ui.button("Reveal in Finder").clicked() {
                            let _ = reveal_in_finder(&entry.path);
                            close_menu = true;
                        }
                        ui.separator();
                        if ui.button("Copy (y)").clicked() {
                            app.execute_action(ActionId::Yank, ctx);
                            close_menu = true;
                        }
                        if ui.button("Cut (x)").clicked() {
                            app.execute_action(ActionId::Cut, ctx);
                            close_menu = true;
                        }
                        if app.workspace.split_mode != SplitMode::Single
                            && ui
                                .button(format!(
                                    "Copy to Pane {} (F6)",
                                    app.workspace.inactive_pane_idx() + 1
                                ))
                                .clicked()
                        {
                            app.copy_to_other_pane(false, ctx);
                            close_menu = true;
                        }
                    }
                    if has_yanked && ui.button("Paste Here (p)").clicked() {
                        app.perform_paste(false, ctx);
                        close_menu = true;
                    }
                    if let Some(entry) = &target.entry {
                        ui.separator();
                        if ui.button("Rename (r)").clicked() {
                            app.modal = Some(ModalState::Rename {
                                from: entry.path.clone(),
                                orig_name: entry.name.clone(),
                                is_dir: entry.dir,
                                input: entry.name.clone(),
                                focus_requested: true,
                            });
                            close_menu = true;
                        }
                        if ui.button("Copy Path (c c)").clicked() {
                            ctx.copy_text(entry.path.clone());
                            app.show_toast("Copied path", false);
                            close_menu = true;
                        }
                        ui.separator();
                        if ui
                            .button(RichText::new("Move to Trash (d / Cmd+Del)").color(t.red))
                            .clicked()
                        {
                            app.execute_action(ActionId::Trash, ctx);
                            close_menu = true;
                        }
                        if ui
                            .button(
                                RichText::new("Delete Permanently (D / Shift+Del)").color(t.red),
                            )
                            .clicked()
                        {
                            app.execute_action(ActionId::DeletePermanent, ctx);
                            close_menu = true;
                        }
                    } else {
                        if ui.button("New File / Folder (a)").clicked() {
                            app.execute_action(ActionId::Create, ctx);
                            close_menu = true;
                        }
                        if ui.button("Refresh (R)").clicked() {
                            app.execute_action(ActionId::Refresh, ctx);
                            close_menu = true;
                        }
                    }
                });
        });

    if close_menu || area_resp.response.clicked_elsewhere() {
        app.context_target = None;
    }
}
