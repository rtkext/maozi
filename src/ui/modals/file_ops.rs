use super::ModalCtx;
use crate::state::HistoryOp;
use eframe::egui::{self, FontId, Key, RichText, ScrollArea, Ui};
use maozi_yazi::Action;
use std::path::Path;

/// Renders the create file/folder modal.
pub(super) fn draw_create(
    mc: &mut ModalCtx<'_>,
    ui: &mut Ui,
    input: &mut String,
    focus_requested: &mut bool,
) {
    let t = mc.theme;
    ui.label(RichText::new("Enter a relative path. End with / to create a directory.").color(t.text_dim));
    let resp = ui.add(
        egui::TextEdit::singleline(input)
            .desired_width(f32::INFINITY)
            .hint_text("filename.txt or folder/")
            .font(FontId::monospace(13.0)),
    );
    if *focus_requested {
        resp.request_focus();
        *focus_requested = false;
    }
    let submitted = resp.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        if ui.button("Cancel").clicked() {
            *mc.close_win = true;
        }
        if (ui.button("Create").clicked() || submitted) && !input.trim().is_empty() {
            mc.app.dispatch_pane(
                mc.pane_id,
                Action::Create {
                    name: input.clone(),
                },
                HistoryOp::None,
                mc.ctx,
            );
            *mc.close_win = true;
        }
    });
}

/// Renders the single-item rename modal with stem pre-selection.
pub(super) fn draw_rename(
    mc: &mut ModalCtx<'_>,
    ui: &mut Ui,
    from: &str,
    orig_name: &str,
    is_dir: bool,
    input: &mut String,
    focus_requested: &mut bool,
) {
    let mut output = egui::TextEdit::singleline(input)
        .desired_width(f32::INFINITY)
        .font(FontId::monospace(13.0))
        .show(ui);
    if *focus_requested {
        output.response.request_focus();
        let end = if !is_dir
            && let Some(dot) = orig_name.rfind('.')
            && dot > 0
        {
            dot
        } else {
            input.chars().count()
        };
        output.state.cursor.set_char_range(Some(egui::text::CCursorRange::two(
            egui::text::CCursor::new(0),
            egui::text::CCursor::new(end),
        )));
        output.state.store(mc.ctx, output.response.id);
        *focus_requested = false;
    }
    let submitted = output.response.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        if ui.button("Cancel").clicked() {
            *mc.close_win = true;
        }
        if ui.button("Rename").clicked() || submitted {
            let trimmed = input.trim().to_owned();
            if !trimmed.is_empty() && trimmed != orig_name {
                mc.app.dispatch_pane(
                    mc.pane_id,
                    Action::Rename {
                        from: from.to_owned(),
                        to_name: trimmed,
                    },
                    HistoryOp::None,
                    mc.ctx,
                );
            }
            *mc.close_win = true;
        }
    });
}

/// Renders the batch rename modal for multiple selected entries.
pub(super) fn draw_bulk_rename(
    mc: &mut ModalCtx<'_>,
    ui: &mut Ui,
    items: &mut [(String, String, String)],
    focus_requested: &mut bool,
) {
    let t = mc.theme;
    ui.label(
        RichText::new("Edit filenames below and apply batch rename (undoable with Cmd+Z):")
            .color(t.text_dim),
    );
    ui.add_space(4.0);
    ScrollArea::vertical().max_height(300.0).show(ui, |ui| {
        for (idx, (_path, orig, new_name)) in items.iter_mut().enumerate() {
            ui.horizontal(|ui| {
                ui.add_sized(
                    [180.0, 22.0],
                    egui::Label::new(
                        RichText::new(orig.as_str())
                            .monospace()
                            .size(12.0)
                            .color(t.text_dim),
                    )
                    .truncate(),
                );
                ui.label(RichText::new("→").color(t.text_muted));
                let resp = ui.add(
                    egui::TextEdit::singleline(new_name)
                        .desired_width(300.0)
                        .font(FontId::monospace(12.0)),
                );
                if idx == 0 && *focus_requested {
                    resp.request_focus();
                    *focus_requested = false;
                }
            });
        }
    });
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        if ui.button("Cancel").clicked() {
            *mc.close_win = true;
        }
        if ui
            .button(RichText::new("Apply Rename").color(t.accent).strong())
            .clicked()
        {
            let pairs: Vec<(String, String)> = items
                .iter()
                .filter(|(_, orig, new_n)| {
                    let trimmed = new_n.trim();
                    !trimmed.is_empty() && trimmed != orig
                })
                .map(|(path, _, new_n)| (path.clone(), new_n.trim().to_owned()))
                .collect();
            if !pairs.is_empty() {
                mc.app.dispatch_pane(
                    mc.pane_id,
                    Action::BulkRename { pairs },
                    HistoryOp::None,
                    mc.ctx,
                );
            }
            *mc.close_win = true;
        }
    });
}

/// Renders the permanent deletion confirmation modal.
pub(super) fn draw_delete_permanent(mc: &mut ModalCtx<'_>, ui: &mut Ui, targets: &[String]) {
    let t = mc.theme;
    let sample: Vec<&str> = targets
        .iter()
        .take(5)
        .filter_map(|p| Path::new(p).file_name().and_then(|n| n.to_str()))
        .collect();
    ui.label(
        RichText::new(format!(
            "Permanently delete {} item(s): {}? This cannot be undone.",
            targets.len(),
            sample.join(", ")
        ))
        .color(t.text_dim),
    );
    ui.add_space(8.0);
    ui.horizontal(|ui| {
        if ui.button("Cancel").clicked() {
            *mc.close_win = true;
        }
        if ui
            .button(RichText::new("Delete Forever").color(t.red).strong())
            .clicked()
        {
            mc.app.dispatch_pane(
                mc.pane_id,
                Action::Remove { permanently: true },
                HistoryOp::None,
                mc.ctx,
            );
            *mc.close_win = true;
        }
    });
}

/// Renders the overwrite confirmation modal for paste / copy-to-pane conflicts.
pub(super) fn draw_overwrite_paste(
    mc: &mut ModalCtx<'_>,
    ui: &mut Ui,
    conflicts: &[String],
    copy_to_other_pane: bool,
    dst_pane: usize,
) {
    let t = mc.theme;
    let preview_list: String = conflicts.iter().take(6).cloned().collect::<Vec<_>>().join(", ");
    ui.label(
        RichText::new(format!(
            "{} item(s) already exist in destination{}: {preview_list}. Overwrite?",
            conflicts.len(),
            if copy_to_other_pane {
                format!(" (P{})", dst_pane + 1)
            } else {
                String::new()
            }
        ))
        .color(t.text_dim),
    );
    ui.add_space(8.0);
    ui.horizontal(|ui| {
        if ui.button("Cancel").clicked() {
            *mc.close_win = true;
        }
        if ui
            .button(RichText::new("Overwrite").color(t.red).strong())
            .clicked()
        {
            if copy_to_other_pane {
                mc.app.copy_to_other_pane(true, mc.ctx);
            } else {
                mc.app.perform_paste(true, mc.ctx);
            }
            *mc.close_win = true;
        }
    });
}
