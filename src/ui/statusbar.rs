use crate::{
    app::GlazaApp,
    state::SplitMode,
    ui::{
        format::{format_size, format_time},
        widgets::{draw_pill, resolve_lua_color},
    },
};
use eframe::egui::{self, Align, Frame, Layout, Margin, RichText, Stroke, Ui};

/// Renders the bottom status bar with mode pill, hovered entry info, selection/yank badges, toast, and cursor position.
pub(crate) fn draw_statusbar(app: &GlazaApp, ui: &mut Ui) {
    let t = &app.ui_theme;
    egui::Panel::bottom("statusbar")
        .frame(
            Frame::new()
                .fill(t.panel_bg)
                .inner_margin(Margin::symmetric(8, 4))
                .stroke(Stroke::new(1.0, t.border)),
        )
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                let pane = app.workspace.active_pane();
                let snap = pane.snapshot.as_ref();
                let entry = pane.hovered_entry();
                let total = snap.map_or(0, |s| s.files.len());
                let sel_count = snap.map_or(0, |s| s.selected.len());
                let yank_count = snap.map_or(0, |s| s.yanked.paths.len());
                let is_cut = snap.is_some_and(|s| s.yanked.is_cut);

                let (mode_txt, mode_bg, mode_fg) = if !app.pending_keys.is_empty() {
                    (
                        app.pending_keys.join(" ").to_uppercase(),
                        t.mode_unset_bg,
                        t.mode_unset_fg,
                    )
                } else if pane.visual_anchor.is_some() {
                    ("VIS".to_owned(), t.mode_select_bg, t.mode_select_fg)
                } else if !pane.filter.is_empty() {
                    ("FIL".to_owned(), t.cyan, t.accent_ink)
                } else if sel_count > 0 {
                    ("SEL".to_owned(), t.mode_select_bg, t.mode_select_fg)
                } else if app.workspace.split_mode == SplitMode::Single {
                    ("NOR".to_owned(), t.mode_normal_bg, t.mode_normal_fg)
                } else {
                    (
                        format!("P{}", pane.id + 1),
                        t.mode_normal_bg,
                        t.mode_normal_fg,
                    )
                };

                draw_pill(ui, &mode_txt, mode_bg, mode_fg);

                if let Some(e) = entry {
                    let sz = if e.dir {
                        "DIR".to_owned()
                    } else {
                        format_size(e.size)
                    };
                    ui.label(
                        RichText::new(sz)
                            .monospace()
                            .size(11.5)
                            .color(t.blue)
                            .strong(),
                    );
                    ui.label(RichText::new(&e.name).monospace().size(11.5).color(t.text));
                } else if let Some(s) = snap {
                    ui.label(
                        RichText::new(&s.cwd)
                            .monospace()
                            .size(11.5)
                            .color(t.text_dim),
                    );
                }

                let mut badges = Vec::new();
                if sel_count > 0 {
                    badges.push(format!("{sel_count} selected"));
                }
                if yank_count > 0 {
                    badges.push(format!(
                        "{yank_count} {}",
                        if is_cut { "cut" } else { "copied" }
                    ));
                }
                if !pane.filter.is_empty() {
                    badges.push(format!("{}/{} shown", pane.visible_entries().len(), total));
                }
                if !badges.is_empty() {
                    ui.label(
                        RichText::new(badges.join(" · "))
                            .monospace()
                            .size(11.5)
                            .color(t.amber),
                    );
                }

                if let Some(statuses) = snap.map(|s| &s.plugin_statuses) {
                    for st in statuses {
                        if !st.text.trim().is_empty() {
                            draw_pill(
                                ui,
                                st.text.trim(),
                                t.elevated_bg,
                                resolve_lua_color(st.color.as_deref(), t),
                            );
                        }
                    }
                }

                if let Some(toast) = &app.toast {
                    ui.label(
                        RichText::new(&toast.text)
                            .monospace()
                            .size(11.5)
                            .color(if toast.is_error { t.red } else { t.green }),
                    );
                }

                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let pos_txt = if total == 0 {
                        "0/0".to_owned()
                    } else {
                        format!("{}/{}", snap.map_or(0, |s| s.cursor) + 1, total)
                    };
                    draw_pill(ui, &pos_txt, t.mode_normal_bg, t.mode_normal_fg);

                    let cursor = snap.map_or(0, |s| s.cursor);
                    let scroll_txt = if total <= 1 || cursor == 0 {
                        "Top".to_owned()
                    } else if cursor + 1 >= total {
                        "Bot".to_owned()
                    } else {
                        format!("{}%", ((cursor + 1) * 100) / total)
                    };
                    draw_pill(ui, &scroll_txt, t.elevated_bg, t.text_dim);

                    if let Some(e) = entry {
                        if let Some(mtime) = e.mtime {
                            ui.label(
                                RichText::new(format_time(mtime))
                                    .monospace()
                                    .size(11.5)
                                    .color(t.text_muted),
                            );
                        }
                        if let Some(perm) = &e.perm {
                            ui.label(
                                RichText::new(perm)
                                    .monospace()
                                    .size(11.5)
                                    .color(t.green),
                            );
                        }
                    }
                });
            });
        });
}
