use super::ModalCtx;
use crate::{
    state::{QuickLookState, SpotModalState, TaskStatus},
    ui::{
        format::format_size,
        theme_bridge::build_multiline_highlight_job,
        widgets::{draw_hex_dump, draw_pill, meta_row},
    },
};
use eframe::egui::{
    self, Align, Color32, CornerRadius, FontId, Frame, Layout, Margin, RichText, ScrollArea,
    Sense, Stroke, Ui, Vec2,
};
use glaza_preview::{PreviewData, format_hex_dump_text};
use std::time::Instant;

/// Renders the file metadata inspection modal (`Tab`).
pub(super) fn draw_spot(
    mc: &mut ModalCtx<'_>,
    ui: &mut Ui,
    spot: &SpotModalState,
) {
    let t = mc.theme;
    let entry = &spot.entry;
    egui::Grid::new("spot_grid")
        .num_columns(2)
        .spacing([14.0, 4.0])
        .show(ui, |ui| {
            meta_row(ui, 110.0, "NAME", &entry.name, t);
            meta_row(ui, 110.0, "PATH", &entry.path, t);
            if let Some(link) = &entry.link_to {
                meta_row(ui, 110.0, "SYMLINK TO", link, t);
            }
            if let Some(m) = spot.meta.as_ref() {
                meta_row(ui, 110.0, "KIND", &m.kind, t);
                meta_row(ui, 110.0, "SIZE", &m.size_text, t);
                meta_row(ui, 110.0, "PERMS", &m.perms, t);
                meta_row(ui, 110.0, "CREATED", &m.created, t);
                meta_row(ui, 110.0, "MODIFIED", &m.modified, t);
                if let Some(app) = &m.opens_with {
                    meta_row(ui, 110.0, "OPENS WITH", app, t);
                }
                if let Some(sum) = &m.checksum {
                    meta_row(ui, 110.0, "SHA-256", sum, t);
                }
            } else {
                meta_row(ui, 110.0, "SIZE", &format_size(entry.size), t);
                if let Some(p) = &entry.perm {
                    meta_row(ui, 110.0, "PERMS", p, t);
                }
            }
        });
    if spot.spot_loading {
        ui.add_space(6.0);
        ui.label(
            RichText::new("Running Yazi spotter plugin…")
                .monospace()
                .size(11.0)
                .color(t.text_muted),
        );
    } else if let Some(plug) = &spot.plugin_name {
        ui.add_space(8.0);
        ui.label(
            RichText::new(format!("YAZI SPOTTER ({plug})"))
                .monospace()
                .size(11.0)
                .strong()
                .color(t.cyan),
        );
        if !spot.plugin_rows.is_empty() {
            egui::Grid::new("spot_plugin_grid")
                .num_columns(2)
                .spacing([14.0, 4.0])
                .show(ui, |ui| {
                    for (k, v) in &spot.plugin_rows {
                        meta_row(ui, 110.0, k, v, t);
                    }
                });
        } else if !spot.plugin_lines.is_empty() {
            for line in spot.plugin_lines.iter().take(24) {
                ui.label(RichText::new(line).monospace().size(11.5).color(t.text_dim));
            }
        }
    }
    ui.add_space(8.0);
    ui.horizontal(|ui| {
        if ui.button("Open With… (O)").clicked() {
            *mc.close_win = true;
            *mc.open_with_entry = Some(entry.clone());
        }
        if ui.button("Close").clicked() {
            *mc.close_win = true;
        }
    });
}

/// Renders the recent & background tasks modal (`w`).
pub(super) fn draw_tasks(mc: &mut ModalCtx<'_>, ui: &mut Ui) {
    let t = mc.theme;
    if mc.app.tasks.tasks.is_empty() {
        ui.label(RichText::new("No background or recent tasks yet.").color(t.text_dim));
    } else {
        ScrollArea::vertical().max_height(320.0).show(ui, |ui| {
            for task in &mc.app.tasks.tasks {
                let (badge, col) = match task.status {
                    TaskStatus::Running => ("RUN", t.amber),
                    TaskStatus::Done => ("OK", t.green),
                    TaskStatus::Failed => ("ERR", t.red),
                };
                ui.horizontal(|ui| {
                    draw_pill(ui, badge, col, t.accent_ink);
                    ui.label(
                        RichText::new(&task.label)
                            .monospace()
                            .size(12.0)
                            .color(t.text),
                    );
                });
                if let Some(detail) = &task.detail {
                    ui.label(
                        RichText::new(detail)
                            .monospace()
                            .size(11.0)
                            .color(t.text_dim),
                    );
                }
                ui.separator();
            }
        });
    }
    if ui.button("Close").clicked() {
        *mc.close_win = true;
    }
}

/// Renders Glaza's native Quick Look modal with editable text saving and zoomable image preview.
pub(super) fn draw_quick_look(mc: &mut ModalCtx<'_>, ui: &mut Ui, ql: &mut QuickLookState) {
    let t = mc.theme.clone();
    let dirty = ql.is_dirty();
    let (has_prev, has_next) = mc.app.quick_look_nav_bounds(&ql.path);

    draw_quick_look_header(mc, ui, ql, dirty, has_prev, has_next);

    if ql.confirm_discard {
        Frame::new()
            .fill(t.elevated_bg)
            .inner_margin(Margin::symmetric(12, 6))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("Unsaved changes in file.")
                            .monospace()
                            .size(11.5)
                            .color(t.amber),
                    );
                    if ui.small_button("Save & Close").clicked() {
                        mc.app.save_quick_look(ql, mc.ctx);
                        if ql.save_error.is_none() {
                            *mc.close_win = true;
                        }
                    }
                    if ui.small_button("Discard & Close").clicked() {
                        *mc.close_win = true;
                    }
                    if ui.small_button("Keep Editing").clicked() {
                        ql.confirm_discard = false;
                    }
                });
            });
    }

    if let Some(err) = &ql.save_error {
        Frame::new()
            .fill(t.elevated_bg)
            .inner_margin(Margin::symmetric(12, 5))
            .show(ui, |ui| {
                ui.label(RichText::new(err).monospace().size(11.5).color(t.red));
            });
    }

    ui.painter().line_segment(
        [
            egui::Pos2::new(ui.available_rect_before_wrap().left(), ui.cursor().top()),
            egui::Pos2::new(ui.available_rect_before_wrap().right(), ui.cursor().top()),
        ],
        Stroke::new(1.0, t.border),
    );

    let is_image = ql.data.raster_dimensions().is_some();
    Frame::new()
        .fill(t.bg)
        .inner_margin(if is_image {
            Margin::symmetric(8, 8)
        } else {
            Margin::symmetric(16, 14)
        })
        .show(ui, |ui| {
            ui.set_min_size(ui.available_size());
            if ql.loading {
                ui.centered_and_justified(|ui| {
                    ui.label(
                        RichText::new(format!("Loading {}…", ql.name))
                            .monospace()
                            .size(12.0)
                            .color(t.text_dim),
                    );
                });
                return;
            }
            if ql.text_buffer.is_some() {
                draw_quick_look_text_editor(ui, ql, &t);
                return;
            }
            if let Some((orig_w, orig_h)) = ql.data.raster_dimensions() {
                draw_quick_look_image(ui, ql, orig_w, orig_h, &t);
                return;
            }
            if let PreviewData::Binary {
                path,
                description,
                mime,
                total_bytes,
                bytes,
            } = ql.data.as_ref()
            {
                draw_quick_look_binary(mc, ui, path, description, mime, *total_bytes, bytes);
                return;
            }
            draw_quick_look_readonly(mc, ui, ql);
        });
}

fn draw_quick_look_header(
    mc: &mut ModalCtx<'_>,
    ui: &mut Ui,
    ql: &mut QuickLookState,
    dirty: bool,
    has_prev: bool,
    has_next: bool,
) {
    let t = mc.theme.clone();
    let mut step_delta: isize = 0;
    let mut pdf_page_target: Option<usize> = None;
    let mut do_save = false;
    let mut do_revert = false;

    Frame::new()
        .fill(t.panel_bg)
        .inner_margin(Margin::symmetric(12, 8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.style_mut().interaction.selectable_labels = false;
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;

                if ui
                    .add_enabled(
                        has_prev,
                        egui::Button::new(
                            RichText::new("<")
                                .monospace()
                                .size(13.0)
                                .color(if has_prev { t.text_bright } else { t.text_muted }),
                        )
                        .frame(false),
                    )
                    .on_hover_text("Previous file (←)")
                    .clicked()
                {
                    step_delta = -1;
                }

                ui.label(
                    RichText::new(&ql.name)
                        .monospace()
                        .size(13.0)
                        .strong()
                        .color(t.text_bright),
                );

                if dirty {
                    ui.label(RichText::new("•").monospace().size(14.0).color(t.amber));
                } else if ql
                    .save_flash_until
                    .is_some_and(|until| Instant::now() < until)
                {
                    draw_pill(ui, "SAVED", t.elevated_bg, t.green);
                } else if ql.text_truncated {
                    draw_pill(ui, "READ-ONLY", t.elevated_bg, t.text_dim);
                }

                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;

                    if ui
                        .add(
                            egui::Button::new(
                                RichText::new("×").monospace().size(14.0).color(t.text_dim),
                            )
                            .frame(false),
                        )
                        .on_hover_text("Close Quick Look (Esc)")
                        .clicked()
                    {
                        if dirty && !ql.confirm_discard {
                            ql.confirm_discard = true;
                        } else {
                            *mc.close_win = true;
                        }
                    }

                    if let Some((orig_width, orig_height)) = ql.data.raster_dimensions() {
                        if let PreviewData::Pdf {
                            page, page_count, ..
                        } = ql.data.as_ref()
                        {
                            if *page_count > 1 {
                                let has_next_p = *page < *page_count;
                                let has_prev_p = *page > 1;
                                if ui
                                    .add_enabled(
                                        has_next_p,
                                        egui::Button::new(
                                            RichText::new("Pg >")
                                                .monospace()
                                                .size(11.0)
                                                .color(if has_next_p { t.text } else { t.text_muted }),
                                        )
                                        .frame(false),
                                    )
                                    .on_hover_text("Next PDF page (PageDown / ])")
                                    .clicked()
                                {
                                    pdf_page_target = Some(*page + 1);
                                }
                                draw_pill(
                                    ui,
                                    &format!("p.{page}/{page_count}"),
                                    t.elevated_bg,
                                    t.cyan,
                                );
                                if ui
                                    .add_enabled(
                                        has_prev_p,
                                        egui::Button::new(
                                            RichText::new("< Pg")
                                                .monospace()
                                                .size(11.0)
                                                .color(if has_prev_p { t.text } else { t.text_muted }),
                                        )
                                        .frame(false),
                                    )
                                    .on_hover_text("Previous PDF page (PageUp / [)")
                                    .clicked()
                                {
                                    pdf_page_target = Some(*page - 1);
                                }
                            } else {
                                draw_pill(ui, "PDF · 1p", t.elevated_bg, t.cyan);
                            }
                        }
                        if let PreviewData::Video {
                            duration_text,
                            codec,
                            ..
                        } = ql.data.as_ref()
                        {
                            let mut meta_parts = Vec::new();
                            if let Some(dur) = duration_text {
                                meta_parts.push(dur.clone());
                            }
                            if let Some(c) = codec {
                                meta_parts.push(c.to_uppercase());
                            }
                            if !meta_parts.is_empty() {
                                draw_pill(
                                    ui,
                                    &meta_parts.join(" · "),
                                    t.elevated_bg,
                                    t.cyan,
                                );
                            }
                        }
                        let effective = if ql.zoom.fit {
                            ql.zoom.last_fit_scale
                        } else {
                            ql.zoom.scale
                        };
                        let pct = (effective * 100.0).round().max(1.0) as usize;
                        if ui
                            .add(
                                egui::Button::new(
                                    RichText::new(format!("{pct}%"))
                                        .monospace()
                                        .size(11.5)
                                        .color(t.text_dim),
                                )
                                .frame(false),
                            )
                            .on_hover_text(format!(
                                "{orig_width}×{orig_height} px — Click for 100%"
                            ))
                            .clicked()
                        {
                            ql.zoom.set_actual_size();
                        }

                        if ui
                            .add(
                                egui::Button::new(
                                    RichText::new("+").monospace().size(13.0).color(t.text),
                                )
                                .fill(t.elevated_bg)
                                .stroke(Stroke::new(1.0, t.border))
                                .corner_radius(CornerRadius::same(4)),
                            )
                            .on_hover_text("Zoom in (+)")
                            .clicked()
                        {
                            ql.zoom.step_in();
                        }

                        let fit_active = ql.zoom.fit;
                        if ui
                            .add(
                                egui::Button::new(
                                    RichText::new("Fit").monospace().size(11.5).color(
                                        if fit_active { t.accent } else { t.text },
                                    ),
                                )
                                .fill(t.elevated_bg)
                                .stroke(Stroke::new(
                                    1.0,
                                    if fit_active { t.accent } else { t.border },
                                ))
                                .corner_radius(CornerRadius::same(4)),
                            )
                            .on_hover_text("Fit to window (0)")
                            .clicked()
                        {
                            ql.zoom.reset_fit();
                        }

                        if ui
                            .add(
                                egui::Button::new(
                                    RichText::new("-").monospace().size(13.0).color(t.text),
                                )
                                .fill(t.elevated_bg)
                                .stroke(Stroke::new(1.0, t.border))
                                .corner_radius(CornerRadius::same(4)),
                            )
                            .on_hover_text("Zoom out (-)")
                            .clicked()
                        {
                            ql.zoom.step_out();
                        }
                    } else if ql.text_buffer.is_some() {
                        if ui
                            .add_enabled(
                                dirty,
                                egui::Button::new(
                                    RichText::new("Revert")
                                        .monospace()
                                        .size(11.5)
                                        .color(if dirty { t.text } else { t.text_muted }),
                                )
                                .fill(t.elevated_bg)
                                .stroke(Stroke::new(1.0, t.border))
                                .corner_radius(CornerRadius::same(4)),
                            )
                            .on_hover_text("Discard unsaved edits")
                            .clicked()
                        {
                            do_revert = true;
                        }

                        if ui
                            .add_enabled(
                                dirty,
                                egui::Button::new(
                                    RichText::new("Save")
                                        .monospace()
                                        .size(11.5)
                                        .strong()
                                        .color(if dirty { t.accent_ink } else { t.text_muted }),
                                )
                                .fill(if dirty { t.accent } else { t.elevated_bg })
                                .stroke(Stroke::new(
                                    1.0,
                                    if dirty { t.accent } else { t.border },
                                ))
                                .corner_radius(CornerRadius::same(4)),
                            )
                            .on_hover_text("Save file (Cmd+S)")
                            .clicked()
                        {
                            do_save = true;
                        }
                    }

                    ui.label(
                        RichText::new(format_size(ql.total_bytes))
                            .monospace()
                            .size(11.5)
                            .color(t.text_dim),
                    );

                    if ui
                        .add_enabled(
                            has_next,
                            egui::Button::new(
                                RichText::new(">").monospace().size(13.0).color(if has_next {
                                    t.text_bright
                                } else {
                                    t.text_muted
                                }),
                            )
                            .frame(false),
                        )
                        .on_hover_text("Next file (→)")
                        .clicked()
                    {
                        step_delta = 1;
                    }
                });
            });
        });

    if do_revert {
        ql.revert_text();
    }
    if do_save {
        mc.app.save_quick_look(ql, mc.ctx);
    }
    if let Some(target_page) = pdf_page_target {
        mc.app.load_quick_look_pdf_page(ql, target_page, mc.ctx);
    } else if step_delta != 0 {
        mc.app.step_quick_look(ql, step_delta, mc.ctx);
    }
}

fn draw_quick_look_text_editor(
    ui: &mut Ui,
    ql: &mut QuickLookState,
    t: &crate::ui::theme_bridge::UiTheme,
) {
    let language = match ql.data.as_ref() {
        PreviewData::Text { language, .. } => language.clone(),
        _ => "text".to_owned(),
    };
    let Some(buf) = &mut ql.text_buffer else {
        return;
    };
    let syntax = t.syntax;
    let font = FontId::monospace(12.5);
    let mut layouter = |ui: &Ui, text_buf: &dyn egui::TextBuffer, wrap_width: f32| {
        let mut job = build_multiline_highlight_job(text_buf.as_str(), &language, &font, &syntax);
        job.wrap.max_width = wrap_width;
        ui.fonts_mut(|f| f.layout_job(job))
    };
    ScrollArea::both()
        .id_salt("ql_text_scroll")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.add_sized(
                ui.available_size(),
                egui::TextEdit::multiline(buf)
                    .code_editor()
                    .frame(Frame::NONE)
                    .desired_width(f32::INFINITY)
                    .layouter(&mut layouter),
            );
        });
}

fn draw_quick_look_image(
    ui: &mut Ui,
    ql: &mut QuickLookState,
    orig_width: usize,
    orig_height: usize,
    t: &crate::ui::theme_bridge::UiTheme,
) {
    let Some(tex) = ql.texture.as_ref() else {
        ui.centered_and_justified(|ui| {
            ui.label(
                RichText::new("Image texture unavailable")
                    .monospace()
                    .color(t.text_dim),
            );
        });
        return;
    };

    let avail = ui.available_size();
    let res = tex.resolution();
    let base_w = orig_width.max(res[0]).max(1);
    let base_h = orig_height.max(res[1]).max(1);
    let (eff_scale, _) = ql.zoom.compute_scales(base_w, base_h, avail);
    let display_size = Vec2::new(
        (base_w as f32 * eff_scale).max(16.0),
        (base_h as f32 * eff_scale).max(16.0),
    );
    let tex_id = tex.id();

    let zoom_delta = ui.input(|i| {
        if i.modifiers.command || i.modifiers.ctrl {
            i.smooth_scroll_delta.y
        } else {
            0.0
        }
    });
    if zoom_delta.abs() > 1.0 && ui.rect_contains_pointer(ui.max_rect()) {
        if zoom_delta > 0.0 {
            ql.zoom.step_in();
        } else {
            ql.zoom.step_out();
        }
    }

    ScrollArea::both()
        .id_salt("ql_img_scroll")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            let vp = ui.available_size();
            let pad_x = ((vp.x - display_size.x) * 0.5).max(0.0);
            let pad_y = ((vp.y - display_size.y) * 0.5).max(0.0);
            let canvas_w = display_size.x.max(vp.x);
            let canvas_h = display_size.y.max(vp.y);
            let (canvas_rect, resp) = ui.allocate_exact_size(
                Vec2::new(canvas_w, canvas_h),
                Sense::click_and_drag(),
            );
            let img_rect = egui::Rect::from_min_size(
                canvas_rect.min + Vec2::new(pad_x, pad_y),
                display_size,
            );
            ui.painter().image(
                tex_id,
                img_rect,
                egui::Rect::from_min_max(egui::Pos2::ZERO, egui::Pos2::new(1.0, 1.0)),
                Color32::WHITE,
            );
            if resp.dragged() {
                ui.scroll_with_delta(resp.drag_delta());
            }
            if resp.double_clicked() {
                if ql.zoom.fit {
                    ql.zoom.set_actual_size();
                } else {
                    ql.zoom.reset_fit();
                }
            }
        });
}

fn draw_quick_look_binary(
    mc: &mut ModalCtx<'_>,
    ui: &mut Ui,
    path: &str,
    description: &str,
    mime: &str,
    total_bytes: u64,
    bytes: &[u8],
) {
    let t = mc.theme;
    ui.horizontal(|ui| {
        ui.label(
            RichText::new(format!(
                "{description} · {mime} · {}",
                format_size(total_bytes)
            ))
            .monospace()
            .size(11.5)
            .color(t.text_dim),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if !bytes.is_empty() && ui.small_button("Copy Hex").clicked() {
                mc.ctx.copy_text(format_hex_dump_text(bytes));
                mc.app.show_toast("Copied hex dump", false);
            }
            if ui.small_button("Open With…").clicked()
                && let Some(entry) = mc
                    .app
                    .workspace
                    .active_pane()
                    .visible_entries()
                    .into_iter()
                    .find(|(_, e)| e.path == path)
                    .map(|(_, e)| e.clone())
            {
                *mc.close_win = true;
                *mc.open_with_entry = Some(entry);
            }
        });
    });
    ui.add_space(6.0);
    draw_hex_dump(ui, "ql_binary_hex_scroll", bytes, total_bytes, 12.0, t);
}

fn draw_quick_look_readonly(mc: &mut ModalCtx<'_>, ui: &mut Ui, ql: &QuickLookState) {
    let t = mc.theme;
    ScrollArea::both()
        .id_salt("ql_ro_scroll")
        .auto_shrink([false, false])
        .show(ui, |ui| match ql.data.as_ref() {
            PreviewData::Text {
                content,
                language,
                truncated,
                ..
            } => {
                if *truncated {
                    ui.label(
                        RichText::new("Preview truncated (large file) — read-only mode.")
                            .monospace()
                            .size(11.0)
                            .color(t.amber),
                    );
                    ui.add_space(4.0);
                }
                let font = FontId::monospace(12.5);
                let job = build_multiline_highlight_job(content, language, &font, &t.syntax);
                ui.label(job);
            }
            PreviewData::Binary { .. } => {}
            PreviewData::Empty { message } => {
                ui.label(RichText::new(message.as_str()).monospace().color(t.text_dim));
            }
            PreviewData::Directory { items, total, .. } => {
                ui.label(
                    RichText::new(format!("Directory ({total} items)"))
                        .monospace()
                        .size(11.5)
                        .color(t.text_muted),
                );
                ui.add_space(4.0);
                for item in items.iter().take(200) {
                    let lbl = if item.dir {
                        format!("{}/", item.name)
                    } else {
                        format!("{}  ({})", item.name, format_size(item.size))
                    };
                    ui.label(
                        RichText::new(lbl)
                            .monospace()
                            .size(12.0)
                            .color(if item.dir { t.blue } else { t.text }),
                    );
                }
            }
            PreviewData::Archive {
                format, entries, ..
            } => {
                ui.label(
                    RichText::new(format!("Archive ({format}, {} entries)", entries.len()))
                        .monospace()
                        .size(11.5)
                        .color(t.text_muted),
                );
                ui.add_space(4.0);
                for entry in entries.iter().take(200) {
                    ui.label(RichText::new(entry).monospace().size(12.0).color(t.text));
                }
            }
            PreviewData::Plugin { plugin, lines, .. } => {
                ui.label(
                    RichText::new(format!("Plugin preview: {plugin}"))
                        .monospace()
                        .size(11.0)
                        .color(t.cyan),
                );
                ui.add_space(4.0);
                for line in lines.iter().take(200) {
                    ui.label(RichText::new(line).monospace().size(12.5).color(t.text));
                }
            }
            PreviewData::Document {
                format,
                content,
                lines,
                truncated,
                ..
            } => {
                ui.horizontal(|ui| {
                    draw_pill(ui, &format!("{format} · {lines} lines"), t.elevated_bg, t.cyan);
                    if *truncated {
                        draw_pill(ui, "TRUNCATED", t.elevated_bg, t.amber);
                    }
                    if ui.small_button("Copy Text").clicked() {
                        mc.ctx.copy_text(content.clone());
                        mc.app.show_toast("Copied document text", false);
                    }
                });
                ui.add_space(6.0);
                ui.add(
                    egui::Label::new(
                        RichText::new(content.as_str())
                            .monospace()
                            .size(12.5)
                            .color(t.text),
                    )
                    .selectable(true),
                );
            }
            PreviewData::Image { .. }
            | PreviewData::Video { .. }
            | PreviewData::Pdf { .. }
            | PreviewData::Cancelled => {}
        });
}
