//! Configurable navigation & action toolbar with lightweight vector SVG icons.

use crate::{
    app::MaoziApp,
    state::{HistoryOp, ModalState, SplitMode},
    ui::{
        format::build_breadcrumbs,
        svg_icons::{SvgIcon, paint_svg_icon},
        theme_bridge::UiTheme,
    },
};
use eframe::egui::{
    self, Align, Color32, CornerRadius, FontId, Frame, Key, Layout, Margin, Pos2, Rect, RichText,
    ScrollArea, Sense, Stroke, Ui, Vec2,
};
use maozi_keymap::ActionId;
use maozi_yazi::Action;
use maozi_yazi_config::{ToolbarItemId, ToolbarStyle};

struct ToolbarSnap {
    can_back: bool,
    can_fwd: bool,
    can_up: bool,
    can_undo: bool,
    has_hovered: bool,
    can_paste: bool,
    show_hidden: bool,
    sort_by: String,
    sort_rev: bool,
    dir_first: bool,
    linemode: String,
    cwd: Option<String>,
    is_split: bool,
    show_preview: bool,
    quicklook_open: bool,
    settings_open: bool,
}

impl ToolbarSnap {
    fn capture(app: &MaoziApp) -> Self {
        let pane = app.workspace.active_pane();
        let snap = pane.snapshot.as_ref();
        Self {
            can_back: !pane.history_back.is_empty(),
            can_fwd: !pane.history_forward.is_empty(),
            can_up: snap.is_some_and(|s| s.parent.is_some()),
            can_undo: snap.is_some_and(|s| s.can_undo),
            has_hovered: pane.hovered_entry().is_some(),
            can_paste: snap.is_some_and(|s| !s.yanked.paths.is_empty()),
            show_hidden: snap.is_some_and(|s| s.pref.show_hidden),
            sort_by: snap
                .map(|s| s.pref.sort_by.clone())
                .unwrap_or_else(|| "natural".into()),
            sort_rev: snap.is_some_and(|s| s.pref.sort_reverse),
            dir_first: snap.is_none_or(|s| s.pref.sort_dir_first),
            linemode: snap
                .map(|s| s.pref.linemode.clone())
                .unwrap_or_else(|| "size".into()),
            cwd: snap.map(|s| s.cwd.clone()),
            is_split: app.workspace.split_mode != SplitMode::Single,
            show_preview: app.preview.show_preview,
            quicklook_open: app.quicklook.is_some(),
            settings_open: matches!(app.modal, Some(ModalState::Settings { .. })),
        }
    }
}

/// Renders the user-configured navigation toolbar with vector SVG icons, breadcrumbs, and controls.
pub(crate) fn draw_toolbar(app: &mut MaoziApp, ui: &mut Ui) {
    let ctx = ui.ctx().clone();
    let t = app.ui_theme.clone();
    let snap = ToolbarSnap::capture(app);
    let style = app.maozi_config.toolbar.style;
    let items = app.maozi_config.toolbar.items.clone();
    let flex_idx = items.iter().position(|id| id.is_flexible());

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

                if let Some(split) = flex_idx {
                    for &item in &items[..split] {
                        draw_toolbar_item(app, ui, &t, &ctx, &snap, style, item);
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 5.0;
                        for &item in items[split + 1..].iter().rev() {
                            if !item.is_flexible() {
                                draw_toolbar_item(app, ui, &t, &ctx, &snap, style, item);
                            }
                        }
                        draw_flexible_item(app, ui, &t, &ctx, &snap, style, items[split]);
                    });
                } else {
                    for &item in &items {
                        draw_toolbar_item(app, ui, &t, &ctx, &snap, style, item);
                    }
                }
            });
        });
}

fn draw_flexible_item(
    app: &mut MaoziApp,
    ui: &mut Ui,
    t: &UiTheme,
    ctx: &egui::Context,
    snap: &ToolbarSnap,
    style: ToolbarStyle,
    item: ToolbarItemId,
) {
    match item {
        ToolbarItemId::Path => draw_path_area(app, ui, t, ctx, style, snap.cwd.as_deref()),
        ToolbarItemId::Spacer => {
            let w = ui.available_width().max(8.0);
            ui.allocate_exact_size(Vec2::new(w, 22.0), Sense::hover());
        }
        _ => {}
    }
}

fn draw_toolbar_item(
    app: &mut MaoziApp,
    ui: &mut Ui,
    t: &UiTheme,
    ctx: &egui::Context,
    snap: &ToolbarSnap,
    style: ToolbarStyle,
    item: ToolbarItemId,
) {
    match item {
        ToolbarItemId::Path | ToolbarItemId::Spacer => {}
        ToolbarItemId::Separator => {
            let (rect, _) = ui.allocate_exact_size(Vec2::new(6.0, 20.0), Sense::hover());
            let x = rect.center().x;
            ui.painter().line_segment(
                [Pos2::new(x, rect.top() + 3.0), Pos2::new(x, rect.bottom() - 3.0)],
                Stroke::new(1.0, t.border_strong),
            );
        }
        ToolbarItemId::Filter => draw_filter_box(app, ui, t, ctx, style),
        ToolbarItemId::Sort => draw_sort_combo(app, ui, t, ctx, snap, style),
        ToolbarItemId::Linemode => draw_linemode_combo(app, ui, t, ctx, snap, style),
        ToolbarItemId::SortReverse => {
            if toolbar_icon_btn(
                ui,
                item,
                "Reverse",
                "Reverse sort",
                true,
                snap.sort_rev,
                true,
                style,
                t,
            ) {
                let pane_id = app.workspace.active_pane;
                app.dispatch_pane(
                    pane_id,
                    Action::Sort {
                        by: snap.sort_by.clone(),
                        reverse: !snap.sort_rev,
                        dir_first: snap.dir_first,
                    },
                    HistoryOp::None,
                    ctx,
                );
            }
        }
        ToolbarItemId::Split => {
            if toolbar_icon_btn(
                ui,
                item,
                "Split",
                "Toggle split pane (Cmd+\\)",
                true,
                snap.is_split,
                false,
                style,
                t,
            ) {
                app.toggle_split(ctx);
            }
        }
        _ => {
            let Some((action, short_label, tip, enabled, active, compact_icon)) =
                action_item_spec(item, snap)
            else {
                return;
            };
            if toolbar_icon_btn(
                ui,
                item,
                short_label,
                tip,
                enabled,
                active,
                compact_icon,
                style,
                t,
            ) {
                app.execute_action(action, ctx);
            }
        }
    }
}

fn action_item_spec(
    item: ToolbarItemId,
    snap: &ToolbarSnap,
) -> Option<(ActionId, &'static str, &'static str, bool, bool, bool)> {
    Some(match item {
        ToolbarItemId::Back => (ActionId::HistoryBack, "Back", "Back (H)", snap.can_back, false, true),
        ToolbarItemId::Forward => (ActionId::HistoryForward, "Fwd", "Forward (L)", snap.can_fwd, false, true),
        ToolbarItemId::Up => (ActionId::Leave, "Up", "Parent directory (h)", snap.can_up, false, true),
        ToolbarItemId::Search => (ActionId::Search, "Search", "Deep search (S)", true, false, false),
        ToolbarItemId::Hidden => (ActionId::ToggleHidden, "Hidden", "Toggle hidden files (.)", true, snap.show_hidden, true),
        ToolbarItemId::Preview => (ActionId::TogglePreview, "Preview", "Toggle preview pane (Cmd+P)", true, snap.show_preview, false),
        ToolbarItemId::Create => (ActionId::Create, "New", "New file / folder (a)", true, false, false),
        ToolbarItemId::Rename => (ActionId::Rename, "Rename", "Rename selected (r)", snap.has_hovered, false, false),
        ToolbarItemId::Copy => (ActionId::Yank, "Copy", "Copy / yank (y)", snap.has_hovered, false, false),
        ToolbarItemId::Cut => (ActionId::Cut, "Cut", "Cut selected (x)", snap.has_hovered, false, false),
        ToolbarItemId::Paste => (ActionId::Paste, "Paste", "Paste yanked (p)", snap.can_paste, false, false),
        ToolbarItemId::Trash => (ActionId::Trash, "Trash", "Move to Trash (d)", snap.has_hovered, false, false),
        ToolbarItemId::Undo => (ActionId::Undo, "Undo", "Undo last file op (Cmd+Z)", snap.can_undo, false, false),
        ToolbarItemId::QuickLook => (ActionId::QuickLook, "Quick Look", "Quick Look (Shift+Space)", snap.has_hovered, snap.quicklook_open, false),
        ToolbarItemId::Spot => (ActionId::Spot, "Info", "File metadata inspector (Tab)", snap.has_hovered, false, false),
        ToolbarItemId::SelectAll => (ActionId::SelectAll, "Select All", "Select all items (Ctrl+A)", true, false, false),
        ToolbarItemId::CopyPath => (ActionId::CopyPath, "Copy Path", "Copy path (c c)", snap.has_hovered, false, false),
        ToolbarItemId::OpenWith => (ActionId::OpenInteractive, "Open With", "Open with… (O)", snap.has_hovered, false, false),
        ToolbarItemId::Shell => (ActionId::ShellBg, "Shell", "Run shell command (! / ;)", true, false, false),
        ToolbarItemId::Tasks => (ActionId::TasksShow, "Tasks", "Background tasks (w)", true, false, false),
        ToolbarItemId::Refresh => (ActionId::Refresh, "Refresh", "Refresh directory (R)", true, false, true),
        ToolbarItemId::Settings => (ActionId::Help, "Config", "Settings & Config (Cmd+, / F1)", true, snap.settings_open, true),
        _ => return None,
    })
}

#[expect(clippy::too_many_arguments)]
fn toolbar_icon_btn(
    ui: &mut Ui,
    item: ToolbarItemId,
    label: &str,
    tooltip: &str,
    enabled: bool,
    active: bool,
    compact_in_mixed: bool,
    style: ToolbarStyle,
    t: &UiTheme,
) -> bool {
    let icon = SvgIcon::for_toolbar_item(item);
    let show_icon = icon.is_some() && style != ToolbarStyle::TextOnly;
    let show_text = match style {
        ToolbarStyle::IconsOnly => icon.is_none(),
        ToolbarStyle::IconAndText => !compact_in_mixed || icon.is_none(),
        ToolbarStyle::TextOnly => true,
    };

    let font = FontId::monospace(11.5);
    let galley = show_text.then(|| {
        ui.fonts_mut(|f| f.layout_no_wrap(label.to_owned(), font.clone(), Color32::WHITE))
    });

    let icon_side = 14.0;
    let pad_x = if show_text { 8.0 } else { 6.0 };
    let gap = if show_icon && show_text { 5.0 } else { 0.0 };
    let text_w = galley.as_ref().map_or(0.0, |g| g.size().x);
    let content_w = (if show_icon { icon_side } else { 0.0 }) + gap + text_w;
    let btn_w = (content_w + pad_x * 2.0).max(26.0);
    let btn_h = 23.0;

    let sense = if enabled { Sense::click() } else { Sense::hover() };
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(btn_w, btn_h), sense);
    let hovered = enabled && resp.hovered();

    let bg = if !enabled {
        t.toolbar_bg
    } else if active {
        t.elevated_bg
    } else if hovered {
        t.row_hover_bg
    } else {
        t.panel_bg
    };
    let border = if !enabled {
        t.border
    } else if active || hovered {
        t.border_strong
    } else {
        t.border
    };
    let fg = if !enabled {
        t.text_muted
    } else if active {
        t.accent
    } else if hovered {
        t.text_bright
    } else {
        t.text
    };

    ui.painter().rect(
        rect,
        CornerRadius::same(5),
        bg,
        Stroke::new(1.0, border),
        egui::StrokeKind::Inside,
    );

    let mut cursor_x = rect.center().x - content_w * 0.5;
    if show_icon && let Some(svg) = icon {
        let icon_rect = Rect::from_min_size(
            Pos2::new(cursor_x, rect.center().y - icon_side * 0.5),
            Vec2::splat(icon_side),
        );
        paint_svg_icon(ui.painter(), svg, icon_rect, fg, 1.45);
        cursor_x += icon_side + gap;
    }
    if let Some(g) = galley {
        let text_pos = Pos2::new(cursor_x, rect.center().y - g.size().y * 0.5);
        ui.painter().galley(text_pos, g, fg);
    }

    let tipped = resp.on_hover_text(tooltip);
    enabled && tipped.clicked()
}

fn draw_sort_combo(
    app: &mut MaoziApp,
    ui: &mut Ui,
    t: &UiTheme,
    ctx: &egui::Context,
    snap: &ToolbarSnap,
    style: ToolbarStyle,
) {
    let mut next_sort = snap.sort_by.clone();
    let label = match snap.sort_by.as_str() {
        "natural" => "Natural",
        "alphabetical" => "Name",
        "mtime" => "Modified",
        "btime" => "Created",
        "size" => "Size",
        "extension" => "Ext",
        "none" => "None",
        "random" => "Random",
        other => other,
    };

    Frame::new()
        .fill(t.panel_bg)
        .stroke(Stroke::new(1.0, t.border))
        .corner_radius(CornerRadius::same(5))
        .inner_margin(Margin::symmetric(5, 1))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 3.0;
                if style != ToolbarStyle::TextOnly {
                    let (icon_r, _) = ui.allocate_exact_size(Vec2::splat(13.5), Sense::hover());
                    paint_svg_icon(ui.painter(), SvgIcon::Sort, icon_r, t.text_dim, 1.4);
                }
                let combo_w = if style == ToolbarStyle::IconsOnly { 28.0 } else { 74.0 };
                let selected = if style == ToolbarStyle::IconsOnly { "" } else { label };
                egui::ComboBox::from_id_salt("sort_combo")
                    .width(combo_w)
                    .selected_text(RichText::new(selected).monospace().size(11.5).color(t.text))
                    .show_ui(ui, |ui| {
                        for (val, title) in [
                            ("natural", "Natural"),
                            ("alphabetical", "Name"),
                            ("mtime", "Modified"),
                            ("btime", "Created"),
                            ("size", "Size"),
                            ("extension", "Ext"),
                            ("none", "None"),
                            ("random", "Random"),
                        ] {
                            ui.selectable_value(&mut next_sort, val.to_owned(), title);
                        }
                    });
            });
        })
        .response
        .on_hover_text(format!("Sort order: {label}"));

    if next_sort != snap.sort_by {
        let pane_id = app.workspace.active_pane;
        app.dispatch_pane(
            pane_id,
            Action::Sort {
                by: next_sort,
                reverse: snap.sort_rev,
                dir_first: snap.dir_first,
            },
            HistoryOp::None,
            ctx,
        );
    }
}

fn draw_linemode_combo(
    app: &mut MaoziApp,
    ui: &mut Ui,
    t: &UiTheme,
    ctx: &egui::Context,
    snap: &ToolbarSnap,
    style: ToolbarStyle,
) {
    let mut next_lm = snap.linemode.clone();
    let label = match snap.linemode.as_str() {
        "size" => "Size",
        "mtime" => "Modified",
        "btime" => "Created",
        "permissions" => "Perms",
        "owner" => "Owner",
        "none" => "Clean",
        other => other,
    };

    Frame::new()
        .fill(t.panel_bg)
        .stroke(Stroke::new(1.0, t.border))
        .corner_radius(CornerRadius::same(5))
        .inner_margin(Margin::symmetric(5, 1))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 3.0;
                if style != ToolbarStyle::TextOnly {
                    let (icon_r, _) = ui.allocate_exact_size(Vec2::splat(13.5), Sense::hover());
                    paint_svg_icon(ui.painter(), SvgIcon::Linemode, icon_r, t.text_dim, 1.4);
                }
                let combo_w = if style == ToolbarStyle::IconsOnly { 28.0 } else { 70.0 };
                let selected = if style == ToolbarStyle::IconsOnly { "" } else { label };
                egui::ComboBox::from_id_salt("linemode_combo")
                    .width(combo_w)
                    .selected_text(RichText::new(selected).monospace().size(11.5).color(t.text))
                    .show_ui(ui, |ui| {
                        for (val, title) in [
                            ("size", "Size"),
                            ("mtime", "Modified"),
                            ("btime", "Created"),
                            ("permissions", "Perms"),
                            ("owner", "Owner"),
                            ("none", "Clean"),
                        ] {
                            ui.selectable_value(&mut next_lm, val.to_owned(), title);
                        }
                    });
            });
        })
        .response
        .on_hover_text(format!("Linemode column: {label}"));

    if next_lm != snap.linemode {
        let pane_id = app.workspace.active_pane;
        app.dispatch_pane(pane_id, Action::Linemode { mode: next_lm }, HistoryOp::None, ctx);
    }
}

fn draw_filter_box(
    app: &mut MaoziApp,
    ui: &mut Ui,
    t: &UiTheme,
    ctx: &egui::Context,
    style: ToolbarStyle,
) {
    Frame::new()
        .fill(t.panel_bg)
        .stroke(Stroke::new(1.0, t.border))
        .corner_radius(CornerRadius::same(5))
        .inner_margin(Margin::symmetric(6, 2))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                if style != ToolbarStyle::TextOnly {
                    let (icon_r, _) = ui.allocate_exact_size(Vec2::splat(13.0), Sense::hover());
                    let active = !app.workspace.active_pane().filter.is_empty();
                    paint_svg_icon(
                        ui.painter(),
                        SvgIcon::Filter,
                        icon_r,
                        if active { t.accent } else { t.text_dim },
                        1.4,
                    );
                }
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
    app: &mut MaoziApp,
    ui: &mut Ui,
    t: &UiTheme,
    ctx: &egui::Context,
    style: ToolbarStyle,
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
                                if style != ToolbarStyle::TextOnly {
                                    let (edit_r, edit_resp) =
                                        ui.allocate_exact_size(Vec2::splat(16.0), Sense::click());
                                    let col = if edit_resp.hovered() {
                                        t.accent
                                    } else {
                                        t.text_muted
                                    };
                                    let icon_r = Rect::from_center_size(
                                        edit_r.center(),
                                        Vec2::splat(12.5),
                                    );
                                    paint_svg_icon(ui.painter(), SvgIcon::Rename, icon_r, col, 1.35);
                                    if edit_resp.on_hover_text("Edit path (Cmd+L)").clicked() {
                                        app.execute_action(ActionId::EditPath, ctx);
                                    }
                                } else if ui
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
