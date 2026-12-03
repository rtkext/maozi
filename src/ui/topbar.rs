use crate::{
    app::GlazaApp,
    state::{HistoryOp, SplitMode},
    ui::theme_bridge::UiTheme,
};
use eframe::egui::{
    self, Align, Color32, CornerRadius, Frame, Layout, Margin, Pos2, RichText, Sense, Stroke, Ui,
    Vec2,
};
use glaza_keymap::ActionId;
use glaza_yazi::{Action, TabInfo};

/// Renders the top tab bar, preview/split toggles, and window drag area.
pub(crate) fn draw_topbar(app: &mut GlazaApp, ui: &mut Ui) {
    let ctx = ui.ctx().clone();
    let t = app.ui_theme.clone();
    egui::Panel::top("topbar")
        .frame(
            Frame::new()
                .fill(t.panel_bg)
                .inner_margin(Margin {
                    left: 10,
                    right: 10,
                    top: 4,
                    bottom: 0,
                })
                .stroke(Stroke::NONE),
        )
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 2.0;

                if cfg!(target_os = "macos") {
                    // Reserve clean space for macOS integrated traffic lights.
                    ui.add_space(68.0);
                }

                draw_tabs_strip(app, ui, &t, &ctx);
                draw_topbar_controls(app, ui, &t, &ctx);
            });
            let bar_rect = ui.min_rect();
            ui.painter().line_segment(
                [
                    Pos2::new(bar_rect.left(), bar_rect.bottom()),
                    Pos2::new(bar_rect.right(), bar_rect.bottom()),
                ],
                Stroke::new(1.0, t.border),
            );
        });
}

fn draw_tabs_strip(app: &mut GlazaApp, ui: &mut Ui, t: &UiTheme, ctx: &egui::Context) {
    let tabs: Vec<TabInfo> = app
        .workspace
        .active_pane()
        .snapshot
        .as_ref()
        .map(|s| s.tabs.clone())
        .unwrap_or_default();
    let active_tab = app.workspace.active_pane().tab_index;
    let other_tab = if app.workspace.split_mode != SplitMode::Single {
        Some(app.workspace.panes[app.workspace.inactive_pane_idx()].tab_index)
    } else {
        None
    };

    let mut switch_to = None;
    let mut close_tab_idx = None;
    let tabs_len = tabs.len();

    for (pos, tab) in tabs.iter().enumerate() {
        let is_active = tab.index == active_tab;
        let is_other = other_tab == Some(tab.index) && !is_active;
        let next_active = tabs.get(pos + 1).is_some_and(|n| n.index == active_tab);
        let fill = if is_active {
            t.tab_active_bg
        } else if is_other {
            t.toolbar_bg
        } else {
            Color32::TRANSPARENT
        };
        let radius = if is_active {
            CornerRadius {
                nw: 7,
                ne: 7,
                sw: 0,
                se: 0,
            }
        } else {
            CornerRadius::same(6)
        };

        Frame::new()
            .fill(fill)
            .stroke(if is_other {
                Stroke::new(1.0, t.border_strong)
            } else {
                Stroke::NONE
            })
            .corner_radius(radius)
            .inner_margin(Margin {
                left: 11,
                right: 8,
                top: 6,
                bottom: 6,
            })
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    let label =
                        if app.workspace.split_mode != SplitMode::Single && (is_active || is_other)
                        {
                            let tag = if is_active {
                                format!("P{}", app.workspace.active_pane + 1)
                            } else {
                                format!("P{}", app.workspace.inactive_pane_idx() + 1)
                            };
                            format!("{}·{}", tab.name, tag)
                        } else {
                            tab.name.clone()
                        };
                    let text_col = if is_active {
                        t.tab_active_fg
                    } else if is_other {
                        t.text_dim
                    } else {
                        t.tab_inactive_fg
                    };
                    let resp = ui.add(
                        egui::Button::new(
                            RichText::new(label)
                                .monospace()
                                .size(t.mono_size)
                                .color(text_col),
                        )
                        .frame(false),
                    );
                    if resp.clicked() && !is_active {
                        switch_to = Some(tab.index);
                    }
                    if tabs_len > 1
                        && ui
                            .add(
                                egui::Button::new(
                                    RichText::new("×")
                                        .monospace()
                                        .size(t.mono_size)
                                        .color(if is_active {
                                            t.text_dim
                                        } else {
                                            t.tab_inactive_fg
                                        }),
                                )
                                .frame(false),
                            )
                            .clicked()
                    {
                        close_tab_idx = Some(tab.index);
                    }
                });
            });

        // Subtle hairline divider "|" between inactive tabs.
        if !is_active && !next_active && pos + 1 < tabs_len {
            let (sep_rect, _) = ui.allocate_exact_size(Vec2::new(4.0, 14.0), Sense::hover());
            ui.painter().line_segment(
                [
                    Pos2::new(sep_rect.center().x, sep_rect.top() + 1.0),
                    Pos2::new(sep_rect.center().x, sep_rect.bottom() - 1.0),
                ],
                Stroke::new(1.0, t.border_strong),
            );
        }
    }

    if let Some(idx) = switch_to {
        let pane_id = app.workspace.active_pane;
        app.workspace.panes[pane_id].tab_index = idx;
        app.dispatch_pane(pane_id, Action::TabSwitch { index: idx }, HistoryOp::None, ctx);
    }
    if let Some(idx) = close_tab_idx {
        app.close_tab(app.workspace.active_pane, idx, ctx);
    }

    if ui
        .add(
            egui::Button::new(RichText::new("+").monospace().size(13.0).color(t.text_muted))
                .frame(false),
        )
        .on_hover_text("New tab (t)")
        .clicked()
    {
        app.execute_action(ActionId::TabNew, ctx);
    }
}

fn draw_topbar_controls(app: &mut GlazaApp, ui: &mut Ui, t: &UiTheme, ctx: &egui::Context) {
    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
        ui.spacing_mut().item_spacing.x = 6.0;

        let prev_on = app.preview.show_preview;
        let prev_btn = egui::Button::new(
            RichText::new("Preview")
                .monospace()
                .size(11.5)
                .color(if prev_on { t.accent } else { t.text_muted }),
        )
        .fill(if prev_on { t.elevated_bg } else { Color32::TRANSPARENT })
        .stroke(Stroke::new(
            1.0,
            if prev_on { t.border_strong } else { t.border },
        ))
        .corner_radius(CornerRadius::same(5));
        if ui
            .add(prev_btn)
            .on_hover_text("Toggle preview pane (Cmd+P)")
            .clicked()
        {
            app.execute_action(ActionId::TogglePreview, ctx);
        }

        let is_split = app.workspace.split_mode != SplitMode::Single;
        let split_btn = egui::Button::new(
            RichText::new("Split")
                .monospace()
                .size(11.5)
                .color(if is_split { t.accent } else { t.text_muted }),
        )
        .fill(if is_split { t.elevated_bg } else { Color32::TRANSPARENT })
        .stroke(Stroke::new(
            1.0,
            if is_split { t.border_strong } else { t.border },
        ))
        .corner_radius(CornerRadius::same(5));
        if ui
            .add(split_btn)
            .on_hover_text("Toggle split pane (Cmd+\\)")
            .clicked()
        {
            app.toggle_split(ctx);
        }

        if is_split {
            let orient_icon = if app.workspace.split_mode == SplitMode::Vertical {
                "H-Split"
            } else {
                "V-Split"
            };
            if ui
                .add(
                    egui::Button::new(
                        RichText::new(orient_icon)
                            .monospace()
                            .size(11.5)
                            .color(t.text_dim),
                    )
                    .fill(t.elevated_bg)
                    .stroke(Stroke::new(1.0, t.border_strong))
                    .corner_radius(CornerRadius::same(5)),
                )
                .on_hover_text("Switch horizontal/vertical split (Cmd+Shift+\\)")
                .clicked()
            {
                app.toggle_split_orientation(ctx);
            }
            if ui
                .add(
                    egui::Button::new(
                        RichText::new("Copy→Pane")
                            .monospace()
                            .size(11.5)
                            .color(t.text_dim),
                    )
                    .fill(t.elevated_bg)
                    .stroke(Stroke::new(1.0, t.border_strong))
                    .corner_radius(CornerRadius::same(5)),
                )
                .on_hover_text("Copy selected to other pane (F6)")
                .clicked()
            {
                app.copy_to_other_pane(false, ctx);
            }
        }

        let gap = ui.available_rect_before_wrap();
        if gap.width() > 8.0 {
            let drag_resp = ui.allocate_rect(gap, Sense::click_and_drag());
            if drag_resp.drag_started() {
                ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
            } else if drag_resp.double_clicked() {
                let is_max = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
                ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(!is_max));
            }
        }
    });
}
