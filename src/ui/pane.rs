use crate::{
    app::GlazaApp,
    state::{ContextTarget, HistoryOp},
    ui::{
        format::{format_home_path, format_linemode},
        theme_bridge::UiTheme,
        widgets::{draw_pill, paint_entry_icon, resolve_lua_color},
    },
};
use eframe::egui::{
    self, Align, FontId, Layout, Modifiers, Pos2, Rect, RichText, ScrollArea, Sense, Stroke, Ui,
    Vec2,
};
use glaza_yazi::{Action, Entry, Snapshot};
use std::{collections::HashSet, path::PathBuf};

/// Interaction triggered by clicking or double-clicking a row in a pane list.
enum ListInteraction {
    Activate(Entry),
    Click { orig_idx: usize, mods: Modifiers },
    Context { orig_idx: usize, entry: Entry },
}

/// Renders the parent directory column in single-pane Miller-column mode.
pub(crate) fn draw_parent_column(
    app: &mut GlazaApp,
    parent_ui: &mut Ui,
    rect: Rect,
    ctx: &egui::Context,
) {
    let t = app.ui_theme.clone();
    let mut child_ui = parent_ui.new_child(egui::UiBuilder::new().max_rect(rect));
    child_ui.set_clip_rect(rect);

    let Some(snap) = app.workspace.active_pane().snapshot.clone() else {
        return;
    };
    if snap.parent_files.is_empty() {
        child_ui.centered_and_justified(|ui| {
            ui.label(
                RichText::new(if snap.parent.is_some() { "Empty" } else { "/" })
                    .monospace()
                    .color(t.text_muted),
            );
        });
        return;
    }

    let row_h = t.row_height;
    let mut clicked: Option<(String, bool)> = None;
    ScrollArea::vertical()
        .id_salt("parent_scroll")
        .auto_shrink([false, false])
        .show_rows(&mut child_ui, row_h, snap.parent_files.len(), |ui, range| {
            for idx in range {
                let entry = &snap.parent_files[idx];
                let is_cur = entry.path == snap.cwd;
                let (row_rect, resp) = ui.allocate_exact_size(
                    Vec2::new(ui.available_width(), row_h),
                    Sense::click(),
                );
                let pill_rect = row_rect.shrink2(Vec2::new(3.0, 1.0));
                if is_cur {
                    ui.painter().rect_filled(pill_rect, 4.0, t.selection_bg);
                    let bar =
                        Rect::from_min_size(pill_rect.left_top(), Vec2::new(2.0, pill_rect.height()));
                    ui.painter().rect_filled(bar, 1.0, t.accent);
                } else if resp.hovered() {
                    ui.painter().rect_filled(pill_rect, 4.0, t.row_hover_bg);
                }

                let fg = if is_cur {
                    t.text_bright
                } else if entry.dir {
                    t.blue
                } else if entry.link {
                    t.cyan
                } else {
                    t.text
                };

                paint_entry_icon(
                    ui.painter(),
                    row_rect.left_center() + Vec2::new(14.0, 0.0),
                    entry.dir,
                    entry.link,
                    &entry.name,
                    fg,
                    &t,
                );
                let text_rect = Rect::from_min_max(
                    Pos2::new(row_rect.left() + 26.0, row_rect.top()),
                    Pos2::new(row_rect.right() - 6.0, row_rect.bottom()),
                );
                ui.painter().with_clip_rect(text_rect).text(
                    Pos2::new(text_rect.left(), row_rect.center().y),
                    egui::Align2::LEFT_CENTER,
                    &entry.name,
                    FontId::monospace(t.mono_size),
                    fg,
                );

                if resp.clicked() {
                    clicked = Some((entry.path.clone(), entry.dir));
                }
            }
        });

    if let Some((path, is_dir)) = clicked {
        let pane_id = app.workspace.active_pane;
        if is_dir {
            app.browse_pane(pane_id, Some(path), HistoryOp::Push, ctx);
        } else {
            app.reveal_in_pane(pane_id, PathBuf::from(path), ctx);
        }
    }
}

/// Renders a file list pane (optionally with a split-pane header bar).
pub(crate) fn draw_pane_panel(
    app: &mut GlazaApp,
    parent_ui: &mut Ui,
    pane_id: usize,
    rect: Rect,
    show_bar: bool,
    ctx: &egui::Context,
) {
    let t = app.ui_theme.clone();
    let is_active = app.workspace.active_pane == pane_id;
    if show_bar {
        let border_col = if is_active { t.accent } else { t.border };
        parent_ui.painter().rect_stroke(
            rect,
            0.0,
            Stroke::new(1.0, border_col),
            egui::StrokeKind::Inside,
        );
    }

    let inner = if show_bar { rect.shrink(1.0) } else { rect };
    let mut child_ui = parent_ui.new_child(egui::UiBuilder::new().max_rect(inner));
    child_ui.set_clip_rect(inner);

    if show_bar {
        draw_pane_header(app, &mut child_ui, pane_id, inner, is_active, &t, ctx);
    }

    let list_rect = if show_bar {
        Rect::from_min_max(Pos2::new(inner.left(), inner.top() + 24.0), inner.max)
    } else {
        inner
    };
    let mut list_ui = child_ui.new_child(egui::UiBuilder::new().max_rect(list_rect));
    list_ui.set_clip_rect(list_rect);

    // Clicking empty space in an inactive pane focuses it.
    if !is_active
        && list_ui.input(|i| i.pointer.primary_pressed())
        && let Some(pos) = list_ui.input(|i| i.pointer.interact_pos())
        && list_rect.contains(pos)
    {
        app.focus_pane(pane_id, ctx);
    }

    let Some(snap) = app.workspace.panes[pane_id].snapshot.clone() else {
        list_ui.centered_and_justified(|ui| {
            ui.label(RichText::new("Starting Yazi…").monospace().color(t.text_muted));
        });
        return;
    };

    let visible: Vec<(usize, Entry)> = {
        let q = app.workspace.panes[pane_id]
            .filter
            .trim()
            .to_ascii_lowercase();
        snap.files
            .iter()
            .enumerate()
            .filter(|(_, e)| q.is_empty() || e.name.to_ascii_lowercase().contains(&q))
            .map(|(i, e)| (i, e.clone()))
            .collect()
    };

    if visible.is_empty() {
        let msg = if app.workspace.panes[pane_id].filter.is_empty() {
            "Empty directory".to_owned()
        } else {
            format!("No matches for \"{}\"", app.workspace.panes[pane_id].filter)
        };
        list_ui.centered_and_justified(|ui| {
            ui.label(RichText::new(msg).monospace().color(t.text_muted));
        });
        return;
    }

    let scroll_to_cursor = app.workspace.panes[pane_id].scroll_to_cursor;
    app.workspace.panes[pane_id].scroll_to_cursor = false;

    let action_after = draw_pane_rows(
        &mut list_ui,
        pane_id,
        &snap,
        &visible,
        is_active,
        scroll_to_cursor,
        &t,
    );

    // Right-click on empty area
    if list_ui.input(|i| i.pointer.secondary_clicked())
        && action_after.is_none()
        && let Some(pos) = list_ui.input(|i| i.pointer.interact_pos())
        && list_rect.contains(pos)
    {
        app.focus_pane(pane_id, ctx);
        app.context_target = Some(ContextTarget {
            pane_id,
            entry: None,
            pos,
        });
    }

    if let Some(inter) = action_after {
        handle_list_interaction(app, pane_id, inter, ctx);
    }
}

fn draw_pane_header(
    app: &mut GlazaApp,
    child_ui: &mut Ui,
    pane_id: usize,
    inner: Rect,
    is_active: bool,
    t: &UiTheme,
    ctx: &egui::Context,
) {
    let bar_rect = Rect::from_min_size(inner.min, Vec2::new(inner.width(), 24.0));
    child_ui.painter().rect_filled(bar_rect, 0.0, t.panel_bg);
    child_ui.painter().line_segment(
        [
            Pos2::new(bar_rect.left(), bar_rect.bottom()),
            Pos2::new(bar_rect.right(), bar_rect.bottom()),
        ],
        Stroke::new(1.0, t.border),
    );
    let mut bar_ui = child_ui.new_child(egui::UiBuilder::new().max_rect(bar_rect));
    let mut want_close_split = false;
    let bar_info = app.workspace.panes[pane_id]
        .snapshot
        .as_ref()
        .map(|s| (format_home_path(&s.cwd, app.home_dir.as_deref()), s.files.len()));
    bar_ui.horizontal(|ui| {
        ui.add_space(6.0);
        draw_pill(
            ui,
            &format!("P{}", pane_id + 1),
            if is_active { t.accent } else { t.elevated_bg },
            if is_active { t.accent_ink } else { t.text_dim },
        );
        if let Some((cwd_disp, count)) = &bar_info {
            ui.label(
                RichText::new(cwd_disp)
                    .monospace()
                    .size(11.0)
                    .color(t.text_dim),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.add_space(4.0);
                if pane_id == 1
                    && ui
                        .small_button("×")
                        .on_hover_text("Close split pane")
                        .clicked()
                {
                    want_close_split = true;
                }
                ui.label(
                    RichText::new(format!("{count}"))
                        .monospace()
                        .size(11.0)
                        .color(t.text_muted),
                );
            });
        }
    });
    if want_close_split {
        app.toggle_split(ctx);
    }
}

fn draw_pane_rows(
    list_ui: &mut Ui,
    pane_id: usize,
    snap: &Snapshot,
    visible: &[(usize, Entry)],
    is_active: bool,
    scroll_to_cursor: bool,
    t: &UiTheme,
) -> Option<ListInteraction> {
    let selected_set: HashSet<&str> = snap.selected.iter().map(String::as_str).collect();
    let yanked_set: HashSet<&str> = snap.yanked.paths.iter().map(String::as_str).collect();
    let is_cut = snap.yanked.is_cut;
    let linemode = snap.pref.linemode.as_str();
    let cursor = snap.cursor;
    let row_h = t.row_height;
    let mut action_after: Option<ListInteraction> = None;

    ScrollArea::vertical()
        .id_salt(("pane_scroll", pane_id))
        .auto_shrink([false, false])
        .show_rows(list_ui, row_h, visible.len(), |ui, range| {
            for vis_idx in range {
                let (orig_idx, entry) = &visible[vis_idx];
                let is_hovered_cursor = *orig_idx == cursor;
                let is_selected = selected_set.contains(entry.path.as_str());
                let is_yanked = yanked_set.contains(entry.path.as_str());

                let (row_rect, resp) = ui.allocate_exact_size(
                    Vec2::new(ui.available_width(), row_h),
                    Sense::click(),
                );
                if scroll_to_cursor && is_hovered_cursor {
                    ui.scroll_to_rect(row_rect, None);
                }

                let pill_rect = row_rect.shrink2(Vec2::new(3.0, 1.0));
                if is_hovered_cursor {
                    let bg = if is_active {
                        t.selection_bg
                    } else {
                        t.inactive_hover_bg
                    };
                    ui.painter().rect_filled(pill_rect, 4.0, bg);
                    if is_active {
                        let bar = Rect::from_min_size(
                            pill_rect.left_top(),
                            Vec2::new(2.0, pill_rect.height()),
                        );
                        ui.painter().rect_filled(bar, 1.0, t.accent);
                    }
                } else if is_selected {
                    ui.painter().rect_filled(pill_rect, 4.0, t.selected_row_bg);
                } else if resp.hovered() {
                    ui.painter().rect_filled(pill_rect, 4.0, t.row_hover_bg);
                }

                if is_selected || is_yanked {
                    let stripe_col = if is_yanked {
                        if is_cut { t.red } else { t.green }
                    } else {
                        t.amber
                    };
                    let stripe = Rect::from_min_size(
                        Pos2::new(pill_rect.left() + 3.0, pill_rect.top() + 3.0),
                        Vec2::new(2.5, pill_rect.height() - 6.0),
                    );
                    ui.painter().rect_filled(stripe, 1.0, stripe_col);
                }

                let fg = if is_hovered_cursor && is_active {
                    t.text_bright
                } else if entry.dir {
                    t.blue
                } else if entry.link {
                    t.cyan
                } else if entry.exec {
                    t.green
                } else if entry.hidden {
                    t.text_muted
                } else {
                    t.text
                };

                paint_entry_icon(
                    ui.painter(),
                    Pos2::new(row_rect.left() + 18.0, row_rect.center().y),
                    entry.dir,
                    entry.link,
                    &entry.name,
                    fg,
                    t,
                );

                let meta_str = format_linemode(entry, linemode);
                let mut right_reserve = if meta_str.is_empty() {
                    8.0
                } else {
                    (meta_str.len() as f32) * 7.5 + 14.0
                };
                if !meta_str.is_empty() {
                    let meta_col = if is_hovered_cursor && is_active {
                        t.text_dim
                    } else {
                        t.text_muted
                    };
                    ui.painter().text(
                        Pos2::new(row_rect.right() - 8.0, row_rect.center().y),
                        egui::Align2::RIGHT_CENTER,
                        &meta_str,
                        FontId::monospace(11.0),
                        meta_col,
                    );
                }

                if let Some(badge) = &entry.badge
                    && !badge.text.trim().is_empty()
                {
                    let b_col = resolve_lua_color(badge.color.as_deref(), t);
                    let badge_text = badge.text.trim();
                    let badge_w = (badge_text.chars().count() as f32 * 6.8 + 10.0).max(20.0);
                    let badge_right = row_rect.right() - right_reserve - 2.0;
                    let badge_rect = Rect::from_min_max(
                        Pos2::new(badge_right - badge_w, row_rect.top() + 3.0),
                        Pos2::new(badge_right, row_rect.bottom() - 3.0),
                    );
                    ui.painter()
                        .rect_filled(badge_rect, egui::CornerRadius::same(4), t.elevated_bg);
                    ui.painter().text(
                        badge_rect.center(),
                        egui::Align2::CENTER_CENTER,
                        badge_text,
                        FontId::monospace(10.0),
                        b_col,
                    );
                    right_reserve += badge_w + 8.0;
                }

                let name_text = match &entry.link_to {
                    Some(target) if entry.link => format!("{} -> {target}", entry.name),
                    _ => entry.name.clone(),
                };
                let text_rect = Rect::from_min_max(
                    Pos2::new(row_rect.left() + 30.0, row_rect.top()),
                    Pos2::new(
                        (row_rect.right() - right_reserve).max(row_rect.left() + 40.0),
                        row_rect.bottom(),
                    ),
                );
                ui.painter().with_clip_rect(text_rect).text(
                    Pos2::new(text_rect.left(), row_rect.center().y),
                    egui::Align2::LEFT_CENTER,
                    name_text,
                    FontId::monospace(t.mono_size),
                    fg,
                );

                if resp.double_clicked() {
                    action_after = Some(ListInteraction::Activate(entry.clone()));
                } else if resp.clicked() {
                    let mods = ui.input(|i| i.modifiers);
                    action_after = Some(ListInteraction::Click {
                        orig_idx: *orig_idx,
                        mods,
                    });
                } else if resp.secondary_clicked() {
                    action_after = Some(ListInteraction::Context {
                        orig_idx: *orig_idx,
                        entry: entry.clone(),
                    });
                }
            }
        });

    action_after
}

fn handle_list_interaction(
    app: &mut GlazaApp,
    pane_id: usize,
    inter: ListInteraction,
    ctx: &egui::Context,
) {
    if app.workspace.active_pane != pane_id {
        app.focus_pane(pane_id, ctx);
    }
    match inter {
        ListInteraction::Activate(entry) => app.activate_entry(&entry, pane_id, ctx),
        ListInteraction::Click { orig_idx, mods } => {
            if mods.command || mods.ctrl {
                app.move_cursor_to(pane_id, orig_idx, ctx);
                app.dispatch_pane(pane_id, Action::Toggle { state: None }, HistoryOp::None, ctx);
                app.workspace.panes[pane_id].anchor_index = Some(orig_idx);
            } else if mods.shift
                && let Some(anchor) = app.workspace.panes[pane_id].anchor_index
            {
                let start = anchor.min(orig_idx);
                let end = anchor.max(orig_idx);
                let range_indices: Vec<usize> = (start..=end).collect();
                let Some((client, switch_to)) = app.ensure_tab_prefix(pane_id) else {
                    return;
                };
                app.spawn_yazi(
                    pane_id,
                    app.workspace.panes[pane_id].nav_seq,
                    HistoryOp::None,
                    ctx,
                    async move {
                        if let Some(tab) = switch_to {
                            client.dispatch(Action::TabSwitch { index: tab }).await?;
                        }
                        for idx in range_indices {
                            client.dispatch(Action::HoverIndex { index: idx }).await?;
                            client
                                .dispatch(Action::Toggle {
                                    state: Some("on".into()),
                                })
                                .await?;
                        }
                        client.dispatch(Action::HoverIndex { index: orig_idx }).await
                    },
                );
            } else {
                app.workspace.panes[pane_id].anchor_index = Some(orig_idx);
                app.move_cursor_to(pane_id, orig_idx, ctx);
            }
        }
        ListInteraction::Context { orig_idx, entry } => {
            app.move_cursor_to(pane_id, orig_idx, ctx);
            let pos = ctx.input(|i| i.pointer.latest_pos().unwrap_or(Pos2::new(100.0, 100.0)));
            app.context_target = Some(ContextTarget {
                pane_id,
                entry: Some(entry),
                pos,
            });
        }
    }
}
