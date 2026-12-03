use crate::{app::GlazaApp, ui::widgets::draw_pill};
use eframe::egui::{self, Align, Frame, Layout, Margin, RichText, Stroke, Vec2};
use glaza_keymap::ActionId;

/// Renders the multi-key chord completion popup ("which-key") when a key prefix is pending.
pub(crate) fn draw_which_popup(app: &mut GlazaApp, ctx: &egui::Context) {
    if app.pending_keys.is_empty() || app.modal.is_some() {
        return;
    }
    let candidates = app.keymap.candidates_for_prefix(&app.pending_keys);
    if candidates.is_empty() {
        return;
    }
    let t = &app.ui_theme;
    let prefix_label = app.pending_keys.join(" ");
    let mut clicked_action: Option<(Option<ActionId>, Option<Vec<String>>)> = None;
    let mut cancel = false;

    egui::Area::new(egui::Id::unique("glaza_which_popup"))
        .order(egui::Order::Foreground)
        .anchor(egui::Align2::RIGHT_BOTTOM, Vec2::new(-14.0, -34.0))
        .show(ctx, |ui| {
            Frame::popup(ui.style())
                .fill(t.which_bg)
                .stroke(Stroke::new(1.0, t.accent))
                .corner_radius(6.0)
                .inner_margin(Margin::symmetric(12, 8))
                .show(ui, |ui| {
                    ui.set_min_width(260.0);
                    ui.horizontal(|ui| {
                        draw_pill(ui, &prefix_label, t.mode_normal_bg, t.mode_normal_fg);
                        ui.label(
                            RichText::new("Press key or click (Esc to cancel)")
                                .size(11.0)
                                .color(t.which_rest),
                        );
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if ui.small_button("×").clicked() {
                                cancel = true;
                            }
                        });
                    });
                    ui.add_space(4.0);
                    ui.separator();
                    egui::Grid::new("which_grid")
                        .num_columns(2)
                        .spacing([12.0, 3.0])
                        .show(ui, |ui| {
                            for cand in &candidates {
                                ui.label(
                                    RichText::new(&cand.key)
                                        .monospace()
                                        .size(12.0)
                                        .strong()
                                        .color(t.which_cand),
                                );
                                if ui
                                    .add(
                                        egui::Button::new(
                                            RichText::new(&cand.desc)
                                                .size(12.0)
                                                .color(t.which_desc),
                                        )
                                        .frame(false),
                                    )
                                    .clicked()
                                {
                                    clicked_action = Some((cand.action, cand.custom_runs.clone()));
                                }
                                ui.end_row();
                            }
                        });
                });
        });

    if cancel {
        app.pending_keys.clear();
    } else if let Some((act, custom)) = clicked_action {
        app.pending_keys.clear();
        if let Some(id) = act {
            app.execute_action(id, ctx);
        } else if let Some(runs) = custom {
            app.execute_custom_yazi_runs(&runs, ctx);
        }
    }
}
