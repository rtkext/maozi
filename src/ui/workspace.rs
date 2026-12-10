use crate::{
    app::MaoziApp,
    state::SplitMode,
    ui::{
        pane::{draw_pane_panel, draw_parent_column},
        preview_pane::draw_shared_preview,
    },
};
use eframe::egui::{self, Frame, Margin, Pos2, Rect, Sense, Ui, Vec2};

/// Renders the central workspace with Miller columns or split panes plus the shared preview panel.
pub(crate) fn draw_workspace(app: &mut MaoziApp, ui: &mut Ui) {
    let ctx = ui.ctx().clone();
    let t = app.ui_theme.clone();
    egui::CentralPanel::default()
        .frame(Frame::new().fill(t.bg).inner_margin(Margin::ZERO))
        .show(ui, |ui| {
            let rect = ui.available_rect_before_wrap();
            if rect.width() <= 10.0 || rect.height() <= 10.0 {
                return;
            }

            let split_w = 4.0;
            let (stage_rect, preview_rect_opt) = if app.preview.show_preview {
                let stage_w = (rect.width() * app.workspace.stage_ratio)
                    .clamp(240.0, (rect.width() - 220.0).max(240.0));
                let stage_r = Rect::from_min_size(rect.min, Vec2::new(stage_w, rect.height()));
                let preview_split_rect = Rect::from_min_size(
                    Pos2::new(stage_r.max.x, rect.min.y),
                    Vec2::new(split_w, rect.height()),
                );
                let preview_r =
                    Rect::from_min_max(Pos2::new(preview_split_rect.max.x, rect.min.y), rect.max);

                // Drag splitter between Left Stage and Shared Preview
                let split_resp = ui.interact(
                    preview_split_rect,
                    ui.make_persistent_id("split_preview"),
                    Sense::drag(),
                );
                let split_color = if split_resp.hovered() || split_resp.dragged() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
                    t.accent
                } else {
                    t.border
                };
                ui.painter()
                    .rect_filled(preview_split_rect, 0.0, split_color);
                if split_resp.dragged() {
                    let delta = split_resp.drag_delta().x;
                    app.workspace.stage_ratio =
                        ((stage_w + delta) / rect.width()).clamp(0.28, 0.78);
                }
                (stage_r, Some(preview_r))
            } else {
                (rect, None)
            };

            match app.workspace.split_mode {
                SplitMode::Single => {
                    let parent_w = (stage_rect.width() * app.workspace.parent_ratio)
                        .clamp(90.0, (stage_rect.width() - 150.0).max(90.0));
                    let parent_rect = Rect::from_min_size(
                        stage_rect.min,
                        Vec2::new(parent_w, stage_rect.height()),
                    );
                    let parent_split_rect = Rect::from_min_size(
                        Pos2::new(parent_rect.max.x, stage_rect.min.y),
                        Vec2::new(split_w, stage_rect.height()),
                    );
                    let current_rect = Rect::from_min_max(
                        Pos2::new(parent_split_rect.max.x, stage_rect.min.y),
                        stage_rect.max,
                    );

                    let p_resp = ui.interact(
                        parent_split_rect,
                        ui.make_persistent_id("split_parent"),
                        Sense::drag(),
                    );
                    let p_col = if p_resp.hovered() || p_resp.dragged() {
                        ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
                        t.accent
                    } else {
                        t.border
                    };
                    ui.painter().rect_filled(parent_split_rect, 0.0, p_col);
                    if p_resp.dragged() {
                        app.workspace.parent_ratio =
                            ((parent_w + p_resp.drag_delta().x) / stage_rect.width())
                                .clamp(0.15, 0.55);
                    }

                    draw_parent_column(app, ui, parent_rect, &ctx);
                    draw_pane_panel(app, ui, 0, current_rect, false, &ctx);
                }
                SplitMode::Horizontal => {
                    let p0_w = (stage_rect.width() * app.workspace.split_ratio)
                        .clamp(130.0, (stage_rect.width() - 130.0).max(130.0));
                    let p0_rect =
                        Rect::from_min_size(stage_rect.min, Vec2::new(p0_w, stage_rect.height()));
                    let mid_split = Rect::from_min_size(
                        Pos2::new(p0_rect.max.x, stage_rect.min.y),
                        Vec2::new(split_w, stage_rect.height()),
                    );
                    let p1_rect = Rect::from_min_max(
                        Pos2::new(mid_split.max.x, stage_rect.min.y),
                        stage_rect.max,
                    );

                    let m_resp = ui.interact(
                        mid_split,
                        ui.make_persistent_id("split_panes_h"),
                        Sense::drag(),
                    );
                    let m_col = if m_resp.hovered() || m_resp.dragged() {
                        ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
                        t.accent
                    } else {
                        t.border_strong
                    };
                    ui.painter().rect_filled(mid_split, 0.0, m_col);
                    if m_resp.dragged() {
                        app.workspace.split_ratio =
                            ((p0_w + m_resp.drag_delta().x) / stage_rect.width()).clamp(0.22, 0.78);
                    }

                    draw_pane_panel(app, ui, 0, p0_rect, true, &ctx);
                    draw_pane_panel(app, ui, 1, p1_rect, true, &ctx);
                }
                SplitMode::Vertical => {
                    let p0_h = (stage_rect.height() * app.workspace.split_ratio)
                        .clamp(110.0, (stage_rect.height() - 110.0).max(110.0));
                    let p0_rect =
                        Rect::from_min_size(stage_rect.min, Vec2::new(stage_rect.width(), p0_h));
                    let mid_split = Rect::from_min_size(
                        Pos2::new(stage_rect.min.x, p0_rect.max.y),
                        Vec2::new(stage_rect.width(), split_w),
                    );
                    let p1_rect = Rect::from_min_max(
                        Pos2::new(stage_rect.min.x, mid_split.max.y),
                        stage_rect.max,
                    );

                    let m_resp = ui.interact(
                        mid_split,
                        ui.make_persistent_id("split_panes_v"),
                        Sense::drag(),
                    );
                    let m_col = if m_resp.hovered() || m_resp.dragged() {
                        ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeVertical);
                        t.accent
                    } else {
                        t.border_strong
                    };
                    ui.painter().rect_filled(mid_split, 0.0, m_col);
                    if m_resp.dragged() {
                        app.workspace.split_ratio = ((p0_h + m_resp.drag_delta().y)
                            / stage_rect.height())
                        .clamp(0.22, 0.78);
                    }

                    draw_pane_panel(app, ui, 0, p0_rect, true, &ctx);
                    draw_pane_panel(app, ui, 1, p1_rect, true, &ctx);
                }
            }

            if let Some(preview_rect) = preview_rect_opt {
                draw_shared_preview(app, ui, preview_rect, &ctx);
            }
        });
}
