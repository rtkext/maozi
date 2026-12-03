use super::ModalCtx;
use crate::{
    state::{SpotModalState, TaskStatus},
    ui::{
        format::format_size,
        widgets::{draw_pill, meta_row},
    },
};
use eframe::egui::{self, RichText, ScrollArea, TextureHandle, Ui, Vec2};
use glaza_preview::PreviewData;

/// Renders the file metadata inspection modal (`Tab`).
pub(super) fn draw_spot(
    mc: &mut ModalCtx<'_>,
    ui: &mut Ui,
    spot: &SpotModalState,
) {
    let t = mc.theme;
    let entry = &spot.entry;
    egui::Grid::new("spot_grid")
        .num_columns(2)
        .spacing([14.0, 4.0])
        .show(ui, |ui| {
            meta_row(ui, 110.0, "NAME", &entry.name, t);
            meta_row(ui, 110.0, "PATH", &entry.path, t);
            if let Some(link) = &entry.link_to {
                meta_row(ui, 110.0, "SYMLINK TO", link, t);
            }
            if let Some(m) = spot.meta.as_ref() {
                meta_row(ui, 110.0, "KIND", &m.kind, t);
                meta_row(ui, 110.0, "SIZE", &m.size_text, t);
                meta_row(ui, 110.0, "PERMS", &m.perms, t);
                meta_row(ui, 110.0, "CREATED", &m.created, t);
                meta_row(ui, 110.0, "MODIFIED", &m.modified, t);
                if let Some(app) = &m.opens_with {
                    meta_row(ui, 110.0, "OPENS WITH", app, t);
                }
                if let Some(sum) = &m.checksum {
                    meta_row(ui, 110.0, "SHA-256", sum, t);
                }
            } else {
                meta_row(ui, 110.0, "SIZE", &format_size(entry.size), t);
                if let Some(p) = &entry.perm {
                    meta_row(ui, 110.0, "PERMS", p, t);
                }
            }
        });
    if spot.spot_loading {
        ui.add_space(6.0);
        ui.label(
            RichText::new("Running Yazi spotter plugin…")
                .monospace()
                .size(11.0)
                .color(t.text_muted),
        );
    } else if let Some(plug) = &spot.plugin_name {
        ui.add_space(8.0);
        ui.label(
            RichText::new(format!("YAZI SPOTTER ({plug})"))
                .monospace()
                .size(11.0)
                .strong()
                .color(t.cyan),
        );
        if !spot.plugin_rows.is_empty() {
            egui::Grid::new("spot_plugin_grid")
                .num_columns(2)
                .spacing([14.0, 4.0])
                .show(ui, |ui| {
                    for (k, v) in &spot.plugin_rows {
                        meta_row(ui, 110.0, k, v, t);
                    }
                });
        } else if !spot.plugin_lines.is_empty() {
            for line in spot.plugin_lines.iter().take(24) {
                ui.label(RichText::new(line).monospace().size(11.5).color(t.text_dim));
            }
        }
    }
    ui.add_space(8.0);
    ui.horizontal(|ui| {
        if ui.button("Open With… (O)").clicked() {
            *mc.close_win = true;
            *mc.open_with_entry = Some(entry.clone());
        }
        if ui.button("Close").clicked() {
            *mc.close_win = true;
        }
    });
}

/// Renders the recent & background tasks modal (`w`).
pub(super) fn draw_tasks(mc: &mut ModalCtx<'_>, ui: &mut Ui) {
    let t = mc.theme;
    if mc.app.tasks.tasks.is_empty() {
        ui.label(RichText::new("No background or recent tasks yet.").color(t.text_dim));
    } else {
        ScrollArea::vertical().max_height(320.0).show(ui, |ui| {
            for task in &mc.app.tasks.tasks {
                let (badge, col) = match task.status {
                    TaskStatus::Running => ("RUN", t.amber),
                    TaskStatus::Done => ("OK", t.green),
                    TaskStatus::Failed => ("ERR", t.red),
                };
                ui.horizontal(|ui| {
                    draw_pill(ui, badge, col, t.accent_ink);
                    ui.label(
                        RichText::new(&task.label)
                            .monospace()
                            .size(12.0)
                            .color(t.text),
                    );
                });
                if let Some(detail) = &task.detail {
                    ui.label(
                        RichText::new(detail)
                            .monospace()
                            .size(11.0)
                            .color(t.text_dim),
                    );
                }
                ui.separator();
            }
        });
    }
    if ui.button("Close").clicked() {
        *mc.close_win = true;
    }
}

/// Renders the fallback Quick Look modal (used on platforms without native Quick Look).
pub(super) fn draw_quick_look(ui: &mut Ui, data: &PreviewData, texture: Option<&TextureHandle>) {
    ScrollArea::both()
        .max_height(520.0)
        .show(ui, |ui| match data {
            PreviewData::Image { .. } => {
                if let Some(tex) = texture {
                    ui.add(
                        egui::Image::new(tex)
                            .max_size(Vec2::new(720.0, 480.0))
                            .maintain_aspect_ratio(true),
                    );
                }
            }
            PreviewData::Text { content, .. } => {
                ui.label(RichText::new(content.as_str()).monospace().size(12.5));
            }
            PreviewData::Binary {
                description,
                mime,
                total_bytes,
                ..
            } => {
                ui.label(
                    RichText::new(format!(
                        "{description}\n{mime}\n{}",
                        format_size(*total_bytes)
                    ))
                    .monospace(),
                );
            }
            PreviewData::Empty { message, .. } => {
                ui.label(RichText::new(message.as_str()).monospace());
            }
            PreviewData::Directory { items, .. } => {
                for item in items.iter().take(100) {
                    ui.label(RichText::new(&item.name).monospace());
                }
            }
            PreviewData::Archive { entries, .. } => {
                for entry in entries.iter().take(100) {
                    ui.label(RichText::new(entry).monospace());
                }
            }
            PreviewData::Plugin { lines, .. } => {
                for line in lines.iter().take(200) {
                    ui.label(RichText::new(line).monospace().size(12.5));
                }
            }
            PreviewData::Cancelled => {}
        });
}
