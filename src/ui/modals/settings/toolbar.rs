use super::{ModalCtx, widgets::tui_section_header};
use crate::ui::{
    svg_icons::{SvgIcon, paint_svg_icon},
    theme_bridge::UiTheme,
};
use eframe::egui::{self, Align, CornerRadius, Frame, Layout, Margin, RichText, Sense, Stroke, Ui, Vec2};
use glaza_yazi_config::{
    TOOLBAR_ITEM_CATALOG, ToolbarConfig, ToolbarItemId, ToolbarStyle, compact_icon_preset,
};

pub(super) fn draw_toolbar_tab(mc: &mut ModalCtx<'_>, ui: &mut Ui, t: &UiTheme) {
    tui_section_header(ui, "Toolbar Style & Presets ([toolbar] in config.toml)", t);
    ui.label(
        RichText::new("Customize visible items, ordering, and SVG icon density. Changes apply live.")
            .monospace()
            .size(11.0)
            .color(t.text_dim),
    );
    ui.add_space(4.0);

    let mut changed = false;

    ui.horizontal(|ui| {
        ui.label(
            RichText::new("toolbar.style")
                .monospace()
                .size(11.5)
                .color(t.text_dim),
        );
        ui.add_space(6.0);
        for candidate in [
            ToolbarStyle::IconAndText,
            ToolbarStyle::IconsOnly,
            ToolbarStyle::TextOnly,
        ] {
            let active = mc.app.glaza_config.toolbar.style == candidate;
            let btn = egui::Button::new(
                RichText::new(candidate.label())
                    .monospace()
                    .size(11.5)
                    .color(if active { t.accent } else { t.text }),
            )
            .fill(if active { t.elevated_bg } else { t.panel_bg })
            .stroke(Stroke::new(1.0, if active { t.accent } else { t.border }))
            .corner_radius(CornerRadius::same(4));
            if ui.add(btn).clicked() && !active {
                mc.app.glaza_config.toolbar.style = candidate;
                changed = true;
            }
        }
    });

    ui.add_space(4.0);
    ui.horizontal(|ui| {
        ui.label(
            RichText::new("Presets:")
                .monospace()
                .size(11.0)
                .color(t.text_muted),
        );
        if ui
            .small_button("Reset Default")
            .on_hover_text("Restore default Glaza toolbar layout and remove [toolbar] override")
            .clicked()
        {
            mc.app.glaza_config.toolbar = ToolbarConfig::default();
            changed = true;
        }
        if ui
            .small_button("Compact Icons")
            .on_hover_text("Icons-only toolbar with file ops, Quick Look, Split & Preview")
            .clicked()
        {
            mc.app.glaza_config.toolbar = compact_icon_preset();
            changed = true;
        }
    });

    ui.add_space(6.0);
    // Live visual preview of the configured item sequence
    Frame::new()
        .fill(t.toolbar_bg)
        .stroke(Stroke::new(1.0, t.border))
        .corner_radius(CornerRadius::same(6))
        .inner_margin(Margin::symmetric(8, 6))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(6.0, 4.0);
                for &id in &mc.app.glaza_config.toolbar.items {
                    if id == ToolbarItemId::Separator {
                        ui.label(RichText::new("|").monospace().size(12.0).color(t.border_strong));
                        continue;
                    }
                    if id.is_flexible() {
                        Frame::new()
                            .fill(t.panel_bg)
                            .stroke(Stroke::new(1.0, t.border))
                            .corner_radius(CornerRadius::same(4))
                            .inner_margin(Margin::symmetric(8, 2))
                            .show(ui, |ui| {
                                ui.label(
                                    RichText::new(id.def().label)
                                        .monospace()
                                        .size(10.5)
                                        .color(t.cyan),
                                );
                            });
                        continue;
                    }
                    Frame::new()
                        .fill(t.panel_bg)
                        .stroke(Stroke::new(1.0, t.border))
                        .corner_radius(CornerRadius::same(4))
                        .inner_margin(Margin::symmetric(5, 3))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 4.0;
                                if let Some(svg) = SvgIcon::for_toolbar_item(id)
                                    && mc.app.glaza_config.toolbar.style != ToolbarStyle::TextOnly
                                {
                                    let (r, _) =
                                        ui.allocate_exact_size(Vec2::splat(12.0), Sense::hover());
                                    paint_svg_icon(ui.painter(), svg, r, t.text, 1.35);
                                }
                                if mc.app.glaza_config.toolbar.style != ToolbarStyle::IconsOnly
                                    || SvgIcon::for_toolbar_item(id).is_none()
                                {
                                    ui.label(
                                        RichText::new(id.def().label)
                                            .monospace()
                                            .size(10.5)
                                            .color(t.text_dim),
                                    );
                                }
                            });
                        });
                }
            });
        });

    ui.add_space(10.0);
    tui_section_header(ui, "Active Items (Order Left → Right)", t);

    let mut swap_pair: Option<(usize, usize)> = None;
    let mut remove_idx: Option<usize> = None;
    let len = mc.app.glaza_config.toolbar.items.len();

    for (idx, &item) in mc.app.glaza_config.toolbar.items.iter().enumerate() {
        let def = item.def();
        Frame::new()
            .fill(t.panel_bg)
            .stroke(Stroke::new(1.0, t.border))
            .corner_radius(CornerRadius::same(5))
            .inner_margin(Margin::symmetric(8, 4))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    if let Some(svg) = SvgIcon::for_toolbar_item(item) {
                        let (r, _) = ui.allocate_exact_size(Vec2::splat(14.0), Sense::hover());
                        paint_svg_icon(ui.painter(), svg, r, t.accent, 1.4);
                    } else {
                        ui.label(
                            RichText::new(if item == ToolbarItemId::Separator { "|" } else { "↔" })
                                .monospace()
                                .size(12.0)
                                .color(t.cyan),
                        );
                    }
                    ui.label(
                        RichText::new(def.label)
                            .monospace()
                            .size(11.5)
                            .color(t.text_bright),
                    );
                    ui.label(
                        RichText::new(def.key)
                            .monospace()
                            .size(10.5)
                            .color(t.text_muted),
                    );

                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.small_button("×").on_hover_text("Remove").clicked() {
                            remove_idx = Some(idx);
                        }
                        if ui
                            .add_enabled(idx + 1 < len, egui::Button::new("↓").small())
                            .on_hover_text("Move right / down")
                            .clicked()
                        {
                            swap_pair = Some((idx, idx + 1));
                        }
                        if ui
                            .add_enabled(idx > 0, egui::Button::new("↑").small())
                            .on_hover_text("Move left / up")
                            .clicked()
                        {
                            swap_pair = Some((idx, idx - 1));
                        }
                    });
                });
            });
    }

    if let Some((a, b)) = swap_pair {
        mc.app.glaza_config.toolbar.items.swap(a, b);
        changed = true;
    } else if let Some(idx) = remove_idx {
        mc.app.glaza_config.toolbar.items.remove(idx);
        changed = true;
    }

    ui.add_space(10.0);
    tui_section_header(ui, "Add Toolbar Elements", t);

    let active_items = &mc.app.glaza_config.toolbar.items;
    let mut add_item: Option<ToolbarItemId> = None;

    for category in [
        "Navigation",
        "Layout",
        "Search & View",
        "File Ops",
        "Inspect & Tools",
        "System",
    ] {
        ui.label(
            RichText::new(category)
                .monospace()
                .size(10.5)
                .color(t.text_muted),
        );
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(6.0, 5.0);
            for def in TOOLBAR_ITEM_CATALOG.iter().filter(|d| d.category == category) {
                let already_present = !def.repeatable && active_items.contains(&def.id);
                let enabled = !already_present;
                let resp = Frame::new()
                    .fill(if enabled { t.elevated_bg } else { t.panel_bg })
                    .stroke(Stroke::new(
                        1.0,
                        if enabled { t.border_strong } else { t.border },
                    ))
                    .corner_radius(CornerRadius::same(4))
                    .inner_margin(Margin::symmetric(7, 3))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 5.0;
                            let fg = if enabled { t.text } else { t.text_muted };
                            if let Some(svg) = SvgIcon::for_toolbar_item(def.id) {
                                let (r, _) =
                                    ui.allocate_exact_size(Vec2::splat(12.5), Sense::hover());
                                paint_svg_icon(ui.painter(), svg, r, fg, 1.35);
                            }
                            ui.label(
                                RichText::new(if enabled {
                                    format!("+ {}", def.label)
                                } else {
                                    def.label.to_owned()
                                })
                                .monospace()
                                .size(11.0)
                                .color(fg),
                            );
                        });
                    })
                    .response
                    .interact(if enabled { Sense::click() } else { Sense::hover() });

                if enabled && resp.on_hover_text(format!("Add `{}` to toolbar", def.key)).clicked() {
                    add_item = Some(def.id);
                }
            }
        });
        ui.add_space(2.0);
    }

    if let Some(id) = add_item {
        if id.is_flexible() {
            mc.app.glaza_config.toolbar.items.insert(0, id);
        } else {
            mc.app.glaza_config.toolbar.items.push(id);
        }
        changed = true;
    }

    if changed {
        mc.app.glaza_config.save_config_toml();
    }
}
