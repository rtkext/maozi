use crate::ui::{theme_bridge::UiTheme, widgets::draw_pill};
use eframe::egui::{CornerRadius, RichText, Stroke, Ui};

pub(super) fn tui_section_header(ui: &mut Ui, title: &str, t: &UiTheme) {
    ui.horizontal(|ui| {
        ui.label(
            RichText::new(format!("── {title}"))
                .monospace()
                .size(11.5)
                .strong()
                .color(t.accent),
        );
    });
    ui.add_space(2.0);
}

pub(super) fn tui_key_label(ui: &mut Ui, key: &str, overridden: bool, t: &UiTheme) {
    ui.add_sized(
        [156.0, 20.0],
        eframe::egui::Label::new(
            RichText::new(key)
                .monospace()
                .size(11.5)
                .color(if overridden { t.amber } else { t.cyan }),
        ),
    );
    draw_pill(
        ui,
        if overridden { "maozi" } else { "yazi" },
        t.elevated_bg,
        if overridden { t.amber } else { t.text_muted },
    );
}

pub(super) fn tui_bool_row(
    ui: &mut Ui,
    key: &str,
    desc: &str,
    value: bool,
    overridden: bool,
    t: &UiTheme,
) -> Option<bool> {
    let mut toggled = None;
    ui.horizontal(|ui| {
        tui_key_label(ui, key, overridden, t);
        let box_txt = if value { "[x] true " } else { "[ ] false" };
        if ui
            .add(
                eframe::egui::Button::new(
                    RichText::new(box_txt)
                        .monospace()
                        .size(11.5)
                        .color(if value { t.green } else { t.text_dim }),
                )
                .fill(t.panel_bg)
                .stroke(Stroke::new(1.0, t.border))
                .corner_radius(CornerRadius::same(4)),
            )
            .clicked()
        {
            toggled = Some(!value);
        }
        ui.label(
            RichText::new(desc)
                .monospace()
                .size(11.0)
                .color(t.text_muted),
        );
    });
    toggled
}

fn tui_stepper_buttons(
    ui: &mut Ui,
    display: &str,
    can_dec: bool,
    can_inc: bool,
    t: &UiTheme,
) -> i8 {
    let mut delta = 0;
    if ui.small_button("−").clicked() && can_dec {
        delta = -1;
    }
    ui.label(
        RichText::new(display)
            .monospace()
            .size(11.5)
            .strong()
            .color(t.text_bright),
    );
    if ui.small_button("+").clicked() && can_inc {
        delta = 1;
    }
    delta
}

pub(super) fn tui_stepper_usize(
    ui: &mut Ui,
    _id: &str,
    val: usize,
    min: usize,
    max: usize,
    t: &UiTheme,
) -> Option<usize> {
    match tui_stepper_buttons(ui, &format!("{val}"), val > min, val < max, t) {
        -1 => Some(val - 1),
        1 => Some(val + 1),
        _ => None,
    }
}

pub(super) fn tui_stepper_f32(
    ui: &mut Ui,
    _id: &str,
    val: f32,
    step: f32,
    min: f32,
    max: f32,
    t: &UiTheme,
) -> Option<f32> {
    match tui_stepper_buttons(
        ui,
        &format!("{val:.1}"),
        val - step >= min - 0.01,
        val + step <= max + 0.01,
        t,
    ) {
        -1 => Some(((val - step) * 2.0).round() / 2.0),
        1 => Some(((val + step) * 2.0).round() / 2.0),
        _ => None,
    }
}
