use crate::{
    app::GlazaApp,
    state::{HistoryOp, ModalState},
    ui::{format::build_breadcrumbs, theme_bridge::UiTheme, widgets::paint_gear_icon},
};
use eframe::egui::{
    self, Align, CornerRadius, FontId, Frame, Key, Layout, Margin, RichText, ScrollArea, Sense,
    Stroke, Ui, Vec2,
};
use glaza_keymap::ActionId;
use glaza_yazi::Action;

/// Renders the navigation toolbar with history buttons, breadcrumbs/path editor, filter, sort, and actions.
pub(crate) fn draw_toolbar(app: &mut GlazaApp, ui: &mut Ui) {
    let ctx = ui.ctx().clone();
    let t = app.ui_theme.clone();
    egui::Panel::top("toolbar")
        .frame(
            Frame::new()
                .fill(t.toolbar_bg)
                .inner_margin(Margin::symmetric(10, 6))
                .stroke(Stroke::new(1.0, t.border)),
        )
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 5.0;

                let pane = app.workspace.active_pane();
                let can_back = !pane.history_back.is_empty();
                let can_fwd = !pane.history_forward.is_empty();
                let can_up = pane.snapshot.as_ref().is_some_and(|s| s.parent.is_some());
                let can_undo = pane.snapshot.as_ref().is_some_and(|s| s.can_undo);
                let show_hidden = pane.snapshot.as_ref().is_some_and(|s| s.pref.show_hidden);
                let sort_by = pane
                    .snapshot
                    .as_ref()
                    .map(|s| s.pref.sort_by.clone())
                    .unwrap_or_else(|| "natural".into());
                let sort_rev = pane.snapshot.as_ref().is_some_and(|s| s.pref.sort_reverse);
                let dir_first = pane.snapshot.as_ref().is_none_or(|s| s.pref.sort_dir_first);
                let linemode = pane
                    .snapshot
                    .as_ref()
                    .map(|s| s.pref.linemode.clone())
                    .unwrap_or_else(|| "size".into());
                let cwd = pane.snapshot.as_ref().map(|s| s.cwd.clone());

                if ui
                    .add_enabled(can_back, egui::Button::new("←"))
                    .on_hover_text("Back (H)")
                    .clicked()
                {
                    app.execute_action(ActionId::HistoryBack, &ctx);
                }
                if ui
                    .add_enabled(can_fwd, egui::Button::new("→"))
                    .on_hover_text("Forward (L)")
                    .clicked()
                {
                    app.execute_action(ActionId::HistoryForward, &ctx);
                }
                if ui
                    .add_enabled(can_up, egui::Button::new("↑"))
                    .on_hover_text("Parent (h)")
                    .clicked()
                {
                    app.execute_action(ActionId::Leave, &ctx);
                }

                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let settings_open = matches!(app.modal, Some(ModalState::Settings { .. }));
                    let (gear_rect, gear_resp) =
                        ui.allocate_exact_size(Vec2::new(26.0, 22.0), Sense::click());
                    let gear_bg = if settings_open {
                        t.elevated_bg
                    } else if gear_resp.hovered() {
                        t.row_hover_bg
                    } else {
                        t.panel_bg
                    };
                    let gear_stroke = if settings_open || gear_resp.hovered() {
                        t.border_strong
                    } else {
                        t.border
                    };
                    let gear_col = if settings_open || gear_resp.hovered() {
                        t.accent
                    } else {
                        t.text_dim
                    };
                    ui.painter().rect(
                        gear_rect,
                        CornerRadius::same(4),
                        gear_bg,
                        Stroke::new(1.0, gear_stroke),
                        egui::StrokeKind::Inside,
                    );
                    paint_gear_icon(ui.painter(), gear_rect.center(), 6.0, gear_col);
                    if gear_resp
                        .on_hover_text("Settings & Config (Cmd+, / F1)")
                        .clicked()
                    {
                        app.execute_action(ActionId::Help, &ctx);
                    }
                    if ui.button("↻").on_hover_text("Refresh (R)").clicked() {
                        app.execute_action(ActionId::Refresh, &ctx);
                    }
                    if ui
                        .add_enabled(can_undo, egui::Button::new("Undo"))
                        .on_hover_text("Undo (Cmd+Z)")
                        .clicked()
                    {
                        app.execute_action(ActionId::Undo, &ctx);
                    }
                    if ui
                        .button("+ New")
                        .on_hover_text("New file/folder (a)")
                        .clicked()
                    {
                        app.execute_action(ActionId::Create, &ctx);
                    }

                    draw_linemode_and_sort(
                        app,
                        ui,
                        &t,
                        &ctx,
                        &linemode,
                        &sort_by,
                        sort_rev,
                        dir_first,
                        show_hidden,
                    );

                    if ui.button("Search").on_hover_text("Deep search (S)").clicked() {
                        app.execute_action(ActionId::Search, &ctx);
                    }

                    draw_filter_box(app, ui, &t, &ctx);
                    draw_path_area(app, ui, &t, &ctx, cwd.as_deref());
                });
            });
        });
}

#[expect(clippy::too_many_arguments)]
fn draw_linemode_and_sort(
    app: &mut GlazaApp,
    ui: &mut Ui,
    t: &UiTheme,
    ctx: &egui::Context,
    linemode: &str,
    sort_by: &str,
    sort_rev: bool,
    dir_first: bool,
    show_hidden: bool,
) {
    let mut next_lm = linemode.to_owned();
    egui::ComboBox::from_id_salt("linemode_combo")
        .width(82.0)
        .selected_text(match linemode {
            "size" => "Size",
            "mtime" => "Modified",
            "btime" => "Created",
            "permissions" => "Perms",
            "owner" => "Owner",
            "none" => "Clean",
            other => other,
        })
        .show_ui(ui, |ui| {
            for (val, label) in [
                ("size", "Size"),
                ("mtime", "Modified"),
                ("btime", "Created"),
                ("permissions", "Perms"),
                ("owner", "Owner"),
                ("none", "Clean"),
            ] {
                ui.selectable_value(&mut next_lm, val.to_owned(), label);
            }
        });
    if next_lm != linemode {
        let pane_id = app.workspace.active_pane;
        app.dispatch_pane(pane_id, Action::Linemode { mode: next_lm }, HistoryOp::None, ctx);
    }

    let rev_btn = egui::Button::new(RichText::new("⇅").color(if sort_rev {
        t.accent
    } else {
        t.text
    }));
    if ui.add(rev_btn).on_hover_text("Reverse sort").clicked() {
        let pane_id = app.workspace.active_pane;
        app.dispatch_pane(
            pane_id,
            Action::Sort {
                by: sort_by.to_owned(),
                reverse: !sort_rev,
                dir_first,
            },
            HistoryOp::None,
            ctx,
        );
    }

    let mut next_sort = sort_by.to_owned();
    egui::ComboBox::from_id_salt("sort_combo")
        .width(82.0)
        .selected_text(match sort_by {
            "natural" => "Natural",
            "alphabetical" => "Name",
            "mtime" => "Modified",
            "btime" => "Created",
            "size" => "Size",
            "extension" => "Ext",
            "none" => "None",
            "random" => "Random",
            other => other,
        })
        .show_ui(ui, |ui| {
            for (val, label) in [
                ("natural", "Natural"),
                ("alphabetical", "Name"),
                ("mtime", "Modified"),
                ("btime", "Created"),
                ("size", "Size"),
                ("extension", "Ext"),
                ("none", "None"),
                ("random", "Random"),
            ] {
                ui.selectable_value(&mut next_sort, val.to_owned(), label);
            }
        });
    if next_sort != sort_by {
        let pane_id = app.workspace.active_pane;
        app.dispatch_pane(
            pane_id,
            Action::Sort {
                by: next_sort,
                reverse: sort_rev,
                dir_first,
            },
            HistoryOp::None,
            ctx,
        );
    }

    let hid_btn = egui::Button::new(RichText::new(".*").color(if show_hidden {
        t.accent
    } else {
        t.text
    }));
    if ui
        .add(hid_btn)
        .on_hover_text("Toggle hidden files (.)")
        .clicked()
    {
        app.execute_action(ActionId::ToggleHidden, ctx);
    }
}

fn draw_filter_box(app: &mut GlazaApp, ui: &mut Ui, t: &UiTheme, ctx: &egui::Context) {
    Frame::new()
        .fill(t.panel_bg)
        .stroke(Stroke::new(1.0, t.border))
        .corner_radius(CornerRadius::same(5))
        .inner_margin(Margin::symmetric(6, 2))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                let pane_id = app.workspace.active_pane;
                if !app.workspace.panes[pane_id].filter.is_empty() && ui.small_button("×").clicked()
                {
                    app.workspace.panes[pane_id].filter.clear();
                }
                let edit = egui::TextEdit::singleline(&mut app.workspace.panes[pane_id].filter)
                    .desired_width(110.0)
                    .hint_text("Filter (f)…")
                    .font(FontId::monospace(12.0));
                let resp = ui
                    .add(edit)
                    .on_hover_text("Yazi --smart filter (smart-case, * ? wildcards, ^ $)");
                if app.nav_input.request_filter_focus {
                    resp.request_focus();
                    app.nav_input.request_filter_focus = false;
                }
                if resp.changed() {
                    let visible: Vec<usize> = app.workspace.panes[pane_id]
                        .visible_entries()
                        .into_iter()
                        .map(|(idx, _)| idx)
                        .collect();
                    let cur = app.workspace.panes[pane_id]
                        .snapshot
                        .as_ref()
                        .map_or(0, |s| s.cursor);
                    if let Some(&first) = visible.first()
                        && !visible.contains(&cur)
                    {
                        app.move_cursor_to(pane_id, first, ctx);
                    }
                }
                if resp.has_focus() && ui.input(|i| i.key_pressed(Key::Escape)) {
                    app.workspace.panes[pane_id].filter.clear();
                    resp.surrender_focus();
                }
            });
        });
}

fn draw_path_area(
    app: &mut GlazaApp,
    ui: &mut Ui,
    t: &UiTheme,
    ctx: &egui::Context,
    cwd: Option<&str>,
) {
    let avail = ui.available_width().max(100.0);
    ui.allocate_ui_with_layout(
        Vec2::new(avail, 24.0),
        Layout::left_to_right(Align::Center),
        |ui| {
            Frame::new()
                .fill(t.panel_bg)
                .stroke(Stroke::new(
                    1.0,
                    if app.nav_input.editing_path {
                        t.accent
                    } else {
                        t.border
                    },
                ))
                .corner_radius(CornerRadius::same(5))
                .inner_margin(Margin::symmetric(6, 2))
                .show(ui, |ui| {
                    if app.nav_input.editing_path {
                        let w = (ui.available_width() - 4.0).max(60.0);
                        let resp = ui.add(
                            egui::TextEdit::singleline(&mut app.nav_input.path_input)
                                .desired_width(w)
                                .font(FontId::monospace(12.0)),
                        );
                        if app.nav_input.request_path_focus {
                            resp.request_focus();
                            app.nav_input.request_path_focus = false;
                        }
                        if resp.lost_focus() {
                            if ui.input(|i| i.key_pressed(Key::Enter)) {
                                let mut target = app.nav_input.path_input.trim().to_owned();
                                if target == "~" {
                                    if let Some(h) = &app.home_dir {
                                        target = h.clone();
                                    }
                                } else if let Some(rest) = target.strip_prefix("~/")
                                    && let Some(h) = &app.home_dir
                                {
                                    target = format!("{h}/{rest}");
                                }
                                app.nav_input.editing_path = false;
                                if !target.is_empty() {
                                    app.browse_pane(
                                        app.workspace.active_pane,
                                        Some(target),
                                        HistoryOp::Push,
                                        ctx,
                                    );
                                }
                            } else {
                                app.nav_input.editing_path = false;
                            }
                        }
                    } else {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 2.0;
                            if let Some(cwd_str) = cwd {
                                let segs = build_breadcrumbs(cwd_str, app.home_dir.as_deref());
                                let last = segs.len().saturating_sub(1);
                                let mut jump = None;
                                ScrollArea::horizontal()
                                    .id_salt("breadcrumbs_scroll")
                                    .max_width((ui.available_width() - 26.0).max(40.0))
                                    .show(ui, |ui| {
                                        ui.horizontal(|ui| {
                                            for (idx, (label, full)) in segs.into_iter().enumerate()
                                            {
                                                if idx > 0 {
                                                    ui.label(
                                                        RichText::new("/")
                                                            .monospace()
                                                            .size(11.0)
                                                            .color(t.text_muted),
                                                    );
                                                }
                                                let color =
                                                    if idx == last { t.green } else { t.cyan };
                                                if ui
                                                    .add(
                                                        egui::Button::new(
                                                            RichText::new(label)
                                                                .monospace()
                                                                .size(12.0)
                                                                .color(color),
                                                        )
                                                        .frame(false),
                                                    )
                                                    .clicked()
                                                {
                                                    jump = Some(full);
                                                }
                                            }
                                        });
                                    });
                                if let Some(path) = jump
                                    && path != cwd_str
                                {
                                    app.browse_pane(
                                        app.workspace.active_pane,
                                        Some(path),
                                        HistoryOp::Push,
                                        ctx,
                                    );
                                }
                            }
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if ui
                                    .small_button("✎")
                                    .on_hover_text("Edit path (Cmd+L)")
                                    .clicked()
                                {
                                    app.execute_action(ActionId::EditPath, ctx);
                                }
                            });
                        });
                    }
                });
        },
    );
}
