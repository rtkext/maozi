use super::{
    ModalCtx,
    widgets::{tui_key_label, tui_section_header, tui_stepper_f32},
};
use crate::ui::theme_bridge::UiTheme;
use eframe::egui::{self, Align, CornerRadius, FontId, Frame, Layout, Margin, RichText, Sense, Stroke, Ui, Vec2};

pub(super) fn draw_appearance_tab(mc: &mut ModalCtx<'_>, ui: &mut Ui, t: &UiTheme) {
    tui_section_header(ui, "Color Scheme & Yazi Flavors", t);
    ui.label(
        RichText::new("Select a built-in theme, your ~/.config/yazi/theme.toml, or an installed flavor.")
            .monospace()
            .size(11.0)
            .color(t.text_dim),
    );
    ui.add_space(4.0);

    let active_id = mc.app.theme_mgr.active_id.clone();
    let options = mc.app.theme_mgr.options.clone();
    let mut picked_theme: Option<String> = None;

    for opt in options {
        let is_active = opt.id == active_id;
        let row_bg = if is_active {
            t.elevated_bg
        } else {
            t.panel_bg
        };
        let row_stroke = Stroke::new(
            1.0,
            if is_active { t.accent } else { t.border },
        );
        let resp = Frame::new()
            .fill(row_bg)
            .stroke(row_stroke)
            .corner_radius(CornerRadius::same(6))
            .inner_margin(Margin::symmetric(10, 6))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(if is_active { "●" } else { "○" })
                            .monospace()
                            .size(12.0)
                            .color(if is_active { t.accent } else { t.text_muted }),
                    );
                    ui.label(
                        RichText::new(&opt.label)
                            .monospace()
                            .size(12.0)
                            .strong()
                            .color(if is_active { t.text_bright } else { t.text }),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(
                            RichText::new(&opt.id)
                                .monospace()
                                .size(10.5)
                                .color(t.text_muted),
                        );
                    });
                });
            })
            .response
            .interact(Sense::click());

        if resp.clicked() && !is_active {
            picked_theme = Some(opt.id);
        }
    }

    if let Some(id) = picked_theme {
        mc.app.set_theme(&id, mc.ctx);
    }

    ui.add_space(6.0);
    // Live palette preview strip
    Frame::new()
        .fill(t.panel_bg)
        .stroke(Stroke::new(1.0, t.border))
        .corner_radius(CornerRadius::same(6))
        .inner_margin(Margin::symmetric(10, 7))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("PALETTE")
                        .monospace()
                        .size(10.5)
                        .color(t.text_muted),
                );
                ui.add_space(6.0);
                for (name, col) in [
                    ("bg", t.bg),
                    ("acc", t.accent),
                    ("blu", t.blue),
                    ("cyn", t.cyan),
                    ("grn", t.green),
                    ("amb", t.amber),
                    ("pur", t.purple),
                    ("red", t.red),
                ] {
                    let (swatch_r, _) = ui.allocate_exact_size(Vec2::new(12.0, 12.0), Sense::hover());
                    ui.painter().rect(
                        swatch_r,
                        CornerRadius::same(3),
                        col,
                        Stroke::new(1.0, t.border_strong),
                        egui::StrokeKind::Inside,
                    );
                    ui.label(
                        RichText::new(name)
                            .monospace()
                            .size(10.5)
                            .color(t.text_dim),
                    );
                }
            });
        });

    ui.add_space(10.0);
    tui_section_header(ui, "Typography & Density ([ui] in config.toml)", t);

    let mut ui_changed = false;
    let cur_theme = mc.app.theme_mgr.theme.clone();
    let available_fonts = mc.app.ensure_system_fonts().to_vec();
    let mut apply_font_spec: Option<String> = None;

    ui.horizontal(|ui| {
        tui_key_label(
            ui,
            "ui.font_family",
            mc.app.maozi_config.ui.font_family.is_some(),
            t,
        );
        let resp = ui.add(
            egui::TextEdit::singleline(&mut mc.app.font_draft)
                .desired_width(185.0)
                .font(FontId::monospace(11.5))
                .hint_text("Menlo / JetBrains Mono / path.ttf"),
        );
        if resp.changed() {
            mc.app.font_error = None;
        }
        let submit_enter = resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));

        egui::ComboBox::from_id_salt("settings_font_picker")
            .width(115.0)
            .selected_text(RichText::new("Installed").monospace().size(11.0))
            .show_ui(ui, |ui| {
                let active_lower = mc
                    .app
                    .maozi_config
                    .ui
                    .font_family
                    .as_deref()
                    .map(str::to_ascii_lowercase);
                for font in available_fonts.iter().take(120) {
                    let selected = active_lower
                        .as_deref()
                        .is_some_and(|a| a == font.name.to_ascii_lowercase());
                    if ui
                        .selectable_label(selected, RichText::new(&font.name).monospace().size(11.0))
                        .on_hover_text(font.path.to_string_lossy().as_ref())
                        .clicked()
                    {
                        apply_font_spec = Some(font.name.clone());
                    }
                }
            });

        if ui.button("Apply Font").clicked() || submit_enter {
            apply_font_spec = Some(mc.app.font_draft.clone());
        }
        if (mc.app.maozi_config.ui.font_family.is_some()
            || !mc.app.font_draft.is_empty()
            || mc.app.font_error.is_some())
            && ui.button("Default").clicked()
        {
            apply_font_spec = Some(String::new());
        }
    });

    if let Some(spec) = apply_font_spec {
        match mc.app.apply_validated_font(&spec, mc.ctx) {
            Ok(()) => {
                let msg = if spec.trim().is_empty() {
                    "Reset font to default".to_owned()
                } else {
                    format!("Applied font: {}", spec.trim())
                };
                mc.app.show_toast(msg, false);
            }
            Err(err) => {
                mc.app.show_toast(err, true);
            }
        }
    }

    if let Some(err) = &mc.app.font_error {
        ui.label(
            RichText::new(err)
                .monospace()
                .size(11.0)
                .color(t.red),
        );
    }

    ui.horizontal(|ui| {
        tui_key_label(
            ui,
            "ui.mono_size",
            mc.app.maozi_config.ui.mono_size.is_some(),
            t,
        );
        if let Some(next) = tui_stepper_f32(ui, "mono_size", cur_theme.mono_size, 0.5, 9.0, 22.0, t) {
            mc.app.maozi_config.ui.mono_size = Some(next);
            ui_changed = true;
        }
        ui.label(
            RichText::new("pt monospace")
                .monospace()
                .size(11.0)
                .color(t.text_muted),
        );
    });

    ui.horizontal(|ui| {
        tui_key_label(
            ui,
            "ui.body_size",
            mc.app.maozi_config.ui.body_size.is_some(),
            t,
        );
        if let Some(next) = tui_stepper_f32(ui, "body_size", cur_theme.body_size, 0.5, 9.0, 22.0, t) {
            mc.app.maozi_config.ui.body_size = Some(next);
            ui_changed = true;
        }
        ui.label(
            RichText::new("pt UI text")
                .monospace()
                .size(11.0)
                .color(t.text_muted),
        );
    });

    ui.horizontal(|ui| {
        tui_key_label(
            ui,
            "ui.row_height",
            mc.app.maozi_config.ui.row_height.is_some(),
            t,
        );
        if let Some(next) = tui_stepper_f32(ui, "row_height", cur_theme.row_height, 1.0, 18.0, 40.0, t) {
            mc.app.maozi_config.ui.row_height = Some(next);
            ui_changed = true;
        }
        ui.label(
            RichText::new("px file row height")
                .monospace()
                .size(11.0)
                .color(t.text_muted),
        );
    });

    if ui_changed {
        mc.app.apply_ui_config(mc.ctx, false);
    }

    ui.add_space(6.0);
    ui.label(
        RichText::new("Tip: custom color overrides can also be placed in ~/.config/maozi/theme.toml.")
            .monospace()
            .size(11.0)
            .color(t.text_muted),
    );
}
