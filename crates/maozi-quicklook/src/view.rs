//! Quick Look OS viewport host and modular preview/editor/PDF rendering views.

use crate::{
    input::process_quicklook_input,
    sizing::{MIN_VIEWPORT_SIZE, compute_target_viewport_size},
    state::{QuickLookConfig, QuickLookNav, QuickLookOutput, QuickLookSession, QuickLookState},
    theme::{QuickLookPalette, build_multiline_highlight_job, draw_hex_dump, draw_pill, format_size},
};
use egui::{
    self, Align, Color32, CornerRadius, FontId, Frame, Layout, Margin, Pos2, RichText, ScrollArea,
    Sense, Stroke, Ui, Vec2, scroll_area::ScrollBarVisibility,
};
use maozi_preview::{PreviewData, format_hex_dump_text};
use std::time::Instant;

impl QuickLookSession {
    /// Displays Quick Look in its own independent OS viewport with monitor-aware auto-sizing.
    pub fn show_viewport(
        &mut self,
        ctx: &egui::Context,
        palette: &QuickLookPalette,
        nav: QuickLookNav,
        cfg: QuickLookConfig,
        extra_close_combos: &[String],
    ) -> QuickLookOutput {
        let mut output = QuickLookOutput::default();
        let monitor_size = ctx.input(|i| i.viewport().monitor_size);
        let init_size = compute_target_viewport_size(
            &self.state.data,
            monitor_size,
            ctx.pixels_per_point(),
        );

        let mut builder = egui::ViewportBuilder::default()
            .with_title(format!("Quick Look — {}", self.state.name))
            .with_inner_size(init_size)
            .with_min_inner_size(MIN_VIEWPORT_SIZE)
            .with_resizable(true);

        if !self.centered_once {
            self.centered_once = true;
            self.state.last_requested_vp_size = Some(init_size);
            if let Some(mon) = monitor_size {
                let pos = Pos2::new(
                    ((mon.x - init_size.x) * 0.5).max(16.0),
                    ((mon.y - init_size.y) * 0.5).max(32.0),
                );
                builder = builder.with_position(pos);
            }
        }

        ctx.show_viewport_immediate(self.viewport_id, builder, |vp_ctx, _class| {
            self.poll(vp_ctx);

            if vp_ctx.input(|i| i.viewport().close_requested()) {
                if self.state.is_dirty() && !self.state.confirm_discard {
                    self.state.confirm_discard = true;
                    vp_ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                } else {
                    output.close = true;
                }
            }

            let current_size = vp_ctx.input(|i| i.viewport().inner_rect.map(|r| r.size()));
            if let (Some(cur), Some(prev_obs)) = (current_size, self.state.last_observed_vp_size) {
                let was_ours = self
                    .state
                    .last_requested_vp_size
                    .is_some_and(|req| (req - cur).length() < 6.0);
                if (cur - prev_obs).length() > 6.0 && !was_ours {
                    self.state.user_resized = true;
                }
            }
            if current_size.is_some() {
                self.state.last_observed_vp_size = current_size;
            }

            if self.state.auto_size_pending && !self.state.loading && !self.state.user_resized {
                let mon = vp_ctx
                    .input(|i| i.viewport().monitor_size)
                    .or(monitor_size);
                let target = compute_target_viewport_size(
                    &self.state.data,
                    mon,
                    vp_ctx.pixels_per_point(),
                );
                self.state.auto_size_pending = false;
                self.state.last_requested_vp_size = Some(target);
                vp_ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(target));
            }

            let key_res = process_quicklook_input(&mut self.state, vp_ctx, extra_close_combos);
            if key_res.close {
                output.close = true;
            }
            if key_res.save
                && let Ok(saved) = self.state.save_text()
            {
                output.saved_path = Some(saved);
            }
            if key_res.step_file != 0 {
                output.step_file = key_res.step_file;
            }

            let vp_ctx_clone = vp_ctx.clone();
            egui::CentralPanel::default()
                .frame(Frame::NONE.fill(palette.bg))
                .show(vp_ctx, |ui| {
                    self.draw_contents(ui, &vp_ctx_clone, palette, nav, cfg, &mut output);
                });

            if output.close {
                self.cancel_loads();
                vp_ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        });

        output
    }

    /// Renders Quick Look's header, edit banner, and content body inside any `egui::Ui`.
    pub fn draw_contents(
        &mut self,
        ui: &mut Ui,
        ctx: &egui::Context,
        palette: &QuickLookPalette,
        nav: QuickLookNav,
        cfg: QuickLookConfig,
        output: &mut QuickLookOutput,
    ) {
        let dirty = self.state.is_dirty();
        draw_header(ui, ctx, &mut self.state, palette, dirty, nav, output);

        if self.state.confirm_discard {
            Frame::new()
                .fill(palette.elevated_bg)
                .inner_margin(Margin::symmetric(12, 6))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new("Unsaved changes in file.")
                                .monospace()
                                .size(11.5)
                                .color(palette.amber),
                        );
                        if ui.small_button("Save & Close").clicked()
                            && let Ok(saved) = self.state.save_text()
                        {
                            output.saved_path = Some(saved);
                            output.close = true;
                        }
                        if ui.small_button("Discard & Close").clicked() {
                            output.close = true;
                        }
                        if ui.small_button("Keep Editing").clicked() {
                            self.state.confirm_discard = false;
                        }
                    });
                });
        }

        if let Some(err) = &self.state.save_error {
            Frame::new()
                .fill(palette.elevated_bg)
                .inner_margin(Margin::symmetric(12, 5))
                .show(ui, |ui| {
                    ui.label(RichText::new(err).monospace().size(11.5).color(palette.red));
                });
        }

        ui.painter().line_segment(
            [
                Pos2::new(ui.available_rect_before_wrap().left(), ui.cursor().top()),
                Pos2::new(ui.available_rect_before_wrap().right(), ui.cursor().top()),
            ],
            Stroke::new(1.0, palette.border),
        );

        let is_pdf = matches!(self.state.data.as_ref(), PreviewData::Pdf { .. });
        let is_media = self.state.data.raster_dimensions().is_some();
        Frame::new()
            .fill(palette.bg)
            .inner_margin(if is_pdf {
                Margin::symmetric(0, 2)
            } else if is_media {
                Margin::symmetric(8, 8)
            } else {
                Margin::symmetric(16, 14)
            })
            .show(ui, |ui| {
                ui.set_min_size(ui.available_size());
                if self.state.loading {
                    ui.centered_and_justified(|ui| {
                        ui.label(
                            RichText::new(format!("Loading {}…", self.state.name))
                                .monospace()
                                .size(12.0)
                                .color(palette.text_dim),
                        );
                    });
                    return;
                }
                if self.state.text_buffer.is_some() {
                    draw_text_editor(ui, &mut self.state, palette);
                    return;
                }
                if matches!(self.state.data.as_ref(), PreviewData::Pdf { .. }) {
                    self.draw_pdf_reader(ui, ctx, palette, cfg);
                    return;
                }
                if let PreviewData::Video {
                    orig_width,
                    orig_height,
                    ..
                } = self.state.data.as_ref()
                {
                    let (ow, oh) = (*orig_width, *orig_height);
                    draw_video_view(ui, &mut self.state, ow, oh, palette);
                    return;
                }
                if let Some((orig_w, orig_h)) = self.state.data.raster_dimensions() {
                    draw_raster_image(ui, &mut self.state, orig_w, orig_h, palette);
                    return;
                }
                if let PreviewData::Binary {
                    path,
                    description,
                    mime,
                    total_bytes,
                    bytes,
                } = self.state.data.as_ref()
                {
                    draw_binary_view(
                        ui,
                        ctx,
                        path,
                        description,
                        mime,
                        *total_bytes,
                        bytes,
                        palette,
                        output,
                    );
                    return;
                }
                draw_readonly_view(ui, ctx, &self.state, palette);
            });
    }

    fn draw_pdf_reader(
        &mut self,
        ui: &mut Ui,
        ctx: &egui::Context,
        palette: &QuickLookPalette,
        cfg: QuickLookConfig,
    ) {
        let PreviewData::Pdf {
            page_count,
            page_sizes,
            orig_width,
            orig_height,
            ..
        } = self.state.data.as_ref()
        else {
            return;
        };
        let page_count = (*page_count).max(1);
        let page_sizes = page_sizes.clone();
        let fallback_dims = (*orig_width, *orig_height);

        let avail = ui.available_size();
        if ui.rect_contains_pointer(ui.max_rect()) {
            let scroll_y = ui.input(|i| {
                if i.modifiers.command || i.modifiers.ctrl {
                    i.smooth_scroll_delta.y
                } else {
                    0.0
                }
            });
            if scroll_y.abs() > 0.5 {
                self.state.pdf_fit_width = false;
                self.state.pdf_zoom_factor =
                    (self.state.pdf_zoom_factor * (1.0 + scroll_y * 0.0025)).clamp(0.35, 3.0);
            }
        }

        let fit_width = (avail.x - 14.0).clamp(260.0, 1600.0);
        let ref_w = page_sizes
            .first()
            .map(|&(w, _)| w as usize)
            .unwrap_or(fallback_dims.0)
            .max(1) as f32;
        let jump_to = self.state.pdf_scroll_to_page.take();
        let mut best_page = self.state.pdf_current_page.clamp(1, page_count);
        let mut best_dist = f32::INFINITY;
        let mut missing_pages: Vec<(bool, usize)> = Vec::new();

        ScrollArea::both()
            .id_salt("ql_pdf_scroll")
            .scroll_bar_visibility(ScrollBarVisibility::AlwaysVisible)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let viewport_rect = ui.clip_rect();
                let prefetch_rect = viewport_rect.expand(avail.y.max(400.0) * 0.9);
                let viewport_center_y = viewport_rect.center().y;

                ui.set_min_width((avail.x - 10.0).max(1.0));
                ui.vertical_centered(|ui| {
                    ui.add_space(2.0);
                    for p_idx in 0..page_count {
                        let p_num = p_idx + 1;
                        let (pw, ph) = page_sizes
                            .get(p_idx)
                            .map(|&(w, h)| (w as usize, h as usize))
                            .unwrap_or(fallback_dims);
                        let pw = pw.max(1) as f32;
                        let ph = ph.max(1) as f32;
                        let page_w =
                            (fit_width * (pw / ref_w).clamp(0.5, 1.8) * self.state.pdf_zoom_factor)
                                .clamp(180.0, 4200.0);
                        let page_h = (page_w * (ph / pw)).max(40.0);

                        let (rect, _) =
                            ui.allocate_exact_size(Vec2::new(page_w, page_h), Sense::hover());
                        if jump_to == Some(p_num) {
                            ui.scroll_to_rect(rect, Some(Align::TOP));
                        }
                        if jump_to.is_none() {
                            let dist = if viewport_center_y >= rect.top()
                                && viewport_center_y <= rect.bottom()
                            {
                                0.0
                            } else {
                                (rect.center().y - viewport_center_y).abs()
                            };
                            if dist < best_dist {
                                best_dist = dist;
                                best_page = p_num;
                            }
                        }

                        if rect.intersects(prefetch_rect) {
                            if rect.intersects(viewport_rect.expand(48.0)) {
                                ui.painter().rect_filled(
                                    rect,
                                    CornerRadius::same(3),
                                    Color32::from_rgb(252, 252, 253),
                                );
                                if let Some(tex) = self.state.pdf_pages.get(&p_num) {
                                    egui::Image::new((tex.id(), rect.size()))
                                        .corner_radius(CornerRadius::same(2))
                                        .paint_at(ui, rect);
                                } else {
                                    ui.painter().text(
                                        rect.center(),
                                        egui::Align2::CENTER_CENTER,
                                        format!("Page {p_num} / {page_count}"),
                                        FontId::monospace(13.0),
                                        Color32::from_gray(115),
                                    );
                                }
                                ui.painter().rect_stroke(
                                    rect,
                                    CornerRadius::same(3),
                                    Stroke::new(1.0, palette.border_strong),
                                    egui::StrokeKind::Outside,
                                );
                            }
                            if !self.state.pdf_pages.contains_key(&p_num)
                                && !self.state.pdf_pending.contains(&p_num)
                            {
                                missing_pages.push((!rect.intersects(viewport_rect), p_num));
                            }
                        }
                        ui.add_space(12.0);
                    }
                });
            });

        if jump_to.is_none() {
            self.state.pdf_current_page = best_page;
        }
        missing_pages.sort_by_key(|&(is_prefetch, p)| (is_prefetch, p));
        let mut available_slots = 4usize.saturating_sub(self.state.pdf_pending.len());
        for (_, p_num) in missing_pages {
            if available_slots == 0 {
                break;
            }
            self.request_pdf_page(p_num, cfg, ctx);
            available_slots -= 1;
        }
    }
}

fn draw_header(
    ui: &mut Ui,
    _ctx: &egui::Context,
    ql: &mut QuickLookState,
    t: &QuickLookPalette,
    dirty: bool,
    nav: QuickLookNav,
    output: &mut QuickLookOutput,
) {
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
                        nav.has_prev,
                        egui::Button::new(
                            RichText::new("<")
                                .monospace()
                                .size(13.0)
                                .color(if nav.has_prev {
                                    t.text_bright
                                } else {
                                    t.text_muted
                                }),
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
                        .on_hover_text("Close Quick Look (Esc / Space)")
                        .clicked()
                    {
                        if dirty && !ql.confirm_discard {
                            ql.confirm_discard = true;
                        } else {
                            output.close = true;
                        }
                    }

                    if let PreviewData::Pdf {
                        page_count,
                        orig_width,
                        orig_height,
                        ..
                    } = ql.data.as_ref()
                    {
                        let total_pages = (*page_count).max(1);
                        let cur_page = ql.pdf_current_page.clamp(1, total_pages);
                        if total_pages > 1 {
                            let has_next_p = cur_page < total_pages;
                            let has_prev_p = cur_page > 1;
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
                                .on_hover_text("Next page (PageDown / ])")
                                .clicked()
                            {
                                pdf_page_target = Some(cur_page + 1);
                            }
                            draw_pill(
                                ui,
                                &format!("p.{cur_page}/{total_pages}"),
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
                                .on_hover_text("Previous page (PageUp / [)")
                                .clicked()
                            {
                                pdf_page_target = Some(cur_page - 1);
                            }
                        } else {
                            draw_pill(ui, "1p", t.elevated_bg, t.cyan);
                        }

                        let pct = (ql.pdf_zoom_factor * 100.0).round().max(1.0) as usize;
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
                                "{orig_width}×{orig_height} pt — Click for Fit Width"
                            ))
                            .clicked()
                        {
                            ql.pdf_reset_fit_width();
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
                            ql.pdf_step_zoom_in();
                        }

                        let fit_active = ql.pdf_fit_width && (ql.pdf_zoom_factor - 1.0).abs() < 0.01;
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
                            .on_hover_text("Fit page width (0)")
                            .clicked()
                        {
                            ql.pdf_reset_fit_width();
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
                            ql.pdf_step_zoom_out();
                        }
                    } else if let Some((orig_width, orig_height)) = ql.data.raster_dimensions() {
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
                            nav.has_next,
                            egui::Button::new(
                                RichText::new(">").monospace().size(13.0).color(if nav.has_next {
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
    if do_save
        && let Ok(saved) = ql.save_text()
    {
        output.saved_path = Some(saved);
    }
    if let Some(target_page) = pdf_page_target {
        ql.pdf_current_page = target_page;
        ql.pdf_scroll_to_page = Some(target_page);
    } else if step_delta != 0 {
        output.step_file = step_delta;
    }
}

fn draw_text_editor(ui: &mut Ui, ql: &mut QuickLookState, t: &QuickLookPalette) {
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

fn draw_video_view(
    ui: &mut Ui,
    ql: &mut QuickLookState,
    orig_width: usize,
    orig_height: usize,
    t: &QuickLookPalette,
) {
    let total_avail = ui.available_size();
    let bar_h = 44.0;
    let video_h = (total_avail.y - bar_h).max(120.0);

    let mut toggle_play_clicked = false;
    ui.allocate_ui_with_layout(
        Vec2::new(total_avail.x, video_h),
        Layout::top_down(Align::Center),
        |ui| {
            let resp = draw_raster_surface(ui, "ql_video_scroll", ql, orig_width, orig_height, t);
            if resp.is_some_and(|r| r.clicked()) {
                toggle_play_clicked = true;
            }
        },
    );

    if toggle_play_clicked && let Some(vp) = &mut ql.video_player {
        vp.player.toggle_play();
    }

    ui.add_space(4.0);
    Frame::new()
        .fill(t.panel_bg)
        .stroke(Stroke::new(1.0, t.border))
        .corner_radius(CornerRadius::same(6))
        .inner_margin(Margin::symmetric(10, 6))
        .show(ui, |ui| {
            ui.set_width((ui.available_width()).max(200.0));
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 10.0;
                if let Some(vp) = &mut ql.video_player {
                    let is_playing = vp.player.is_playing();
                    let play_lbl = if is_playing { "Pause" } else { "Play" };
                    if ui
                        .add(
                            egui::Button::new(
                                RichText::new(play_lbl)
                                    .monospace()
                                    .size(11.5)
                                    .strong()
                                    .color(if is_playing { t.amber } else { t.accent }),
                            )
                            .fill(t.elevated_bg)
                            .stroke(Stroke::new(1.0, t.border))
                            .corner_radius(CornerRadius::same(4)),
                        )
                        .on_hover_text("Play / Pause (Click video or press p)")
                        .clicked()
                    {
                        vp.player.toggle_play();
                    }

                    let dur = vp.player.meta.duration_secs.max(0.01);
                    let live_pos = vp.player.current_position_secs().clamp(0.0, dur);
                    let mut slider_pos = vp.scrub_secs.unwrap_or(live_pos);

                    ui.label(
                        RichText::new(format_media_clock(slider_pos))
                            .monospace()
                            .size(11.5)
                            .color(t.text_bright),
                    );

                    let mute_btn_w = if vp.player.meta.has_audio { 130.0 } else { 90.0 };
                    let slider_w = (ui.available_width() - mute_btn_w).max(80.0);
                    let slider_resp = ui
                        .add_sized(
                            Vec2::new(slider_w, 18.0),
                            egui::Slider::new(&mut slider_pos, 0.0..=dur).show_value(false),
                        )
                        .on_hover_text("Seek timeline (, / . ±5s)");
                    if slider_resp.drag_stopped() {
                        vp.schedule_seek(slider_pos, true);
                    } else if slider_resp.dragged() {
                        vp.schedule_seek(slider_pos, false);
                    } else if slider_resp.changed() {
                        vp.schedule_seek(slider_pos, true);
                    }

                    ui.label(
                        RichText::new(format_media_clock(dur))
                            .monospace()
                            .size(11.5)
                            .color(t.text_dim),
                    );

                    if vp.player.meta.has_audio {
                        let muted = vp.player.is_muted();
                        let mute_lbl = if muted { "Muted" } else { "Audio" };
                        if ui
                            .add(
                                egui::Button::new(
                                    RichText::new(mute_lbl).monospace().size(11.0).color(if muted {
                                        t.red
                                    } else {
                                        t.cyan
                                    }),
                                )
                                .fill(t.elevated_bg)
                                .stroke(Stroke::new(1.0, t.border))
                                .corner_radius(CornerRadius::same(4)),
                            )
                            .on_hover_text("Toggle audio mute (m)")
                            .clicked()
                        {
                            vp.player.set_muted(!muted);
                        }
                    } else {
                        ui.label(
                            RichText::new("NO AUDIO")
                                .monospace()
                                .size(10.5)
                                .color(t.text_muted),
                        );
                    }
                } else if let Some(err) = &ql.video_error {
                    ui.label(
                        RichText::new(format!("Static preview ({err})"))
                            .monospace()
                            .size(11.5)
                            .color(t.amber),
                    );
                } else {
                    ui.label(
                        RichText::new("Initializing video stream…")
                            .monospace()
                            .size(11.5)
                            .color(t.text_dim),
                    );
                }
            });
        });
}

fn format_media_clock(secs: f64) -> String {
    let total = secs.max(0.0).floor() as u64;
    let h = total / 3600;
    let m = (total % 3600) / 60;
    let s = total % 60;
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m:02}:{s:02}")
    }
}

fn draw_raster_image(
    ui: &mut Ui,
    ql: &mut QuickLookState,
    orig_width: usize,
    orig_height: usize,
    t: &QuickLookPalette,
) {
    let _ = draw_raster_surface(ui, "ql_img_scroll", ql, orig_width, orig_height, t);
}

fn draw_raster_surface(
    ui: &mut Ui,
    scroll_id: &str,
    ql: &mut QuickLookState,
    orig_width: usize,
    orig_height: usize,
    t: &QuickLookPalette,
) -> Option<egui::Response> {
    let Some(tex) = ql.texture.as_ref() else {
        ui.centered_and_justified(|ui| {
            ui.label(
                RichText::new("Image texture unavailable")
                    .monospace()
                    .color(t.text_dim),
            );
        });
        return None;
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

    let mut out_resp = None;
    ScrollArea::both()
        .id_salt(scroll_id)
        .auto_shrink([false, false])
        .show(ui, |ui| {
            let vp = ui.available_size();
            let pad_x = ((vp.x - display_size.x) * 0.5).max(0.0);
            let pad_y = ((vp.y - display_size.y) * 0.5).max(0.0);
            let canvas_w = display_size.x.max(vp.x);
            let canvas_h = display_size.y.max(vp.y);
            let (canvas_rect, resp) =
                ui.allocate_exact_size(Vec2::new(canvas_w, canvas_h), Sense::click_and_drag());
            let img_rect =
                egui::Rect::from_min_size(canvas_rect.min + Vec2::new(pad_x, pad_y), display_size);
            ui.painter().image(
                tex_id,
                img_rect,
                egui::Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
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
            out_resp = Some(resp);
        });
    out_resp
}

#[allow(clippy::too_many_arguments)]
fn draw_binary_view(
    ui: &mut Ui,
    ctx: &egui::Context,
    path: &str,
    description: &str,
    mime: &str,
    total_bytes: u64,
    bytes: &[u8],
    t: &QuickLookPalette,
    output: &mut QuickLookOutput,
) {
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
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if !bytes.is_empty() && ui.small_button("Copy Hex").clicked() {
                ctx.copy_text(format_hex_dump_text(bytes));
            }
            if ui.small_button("Open With…").clicked() {
                output.open_with_path = Some(path.to_owned());
                output.close = true;
            }
        });
    });
    ui.add_space(6.0);
    draw_hex_dump(ui, "ql_binary_hex_scroll", bytes, total_bytes, 12.0, t);
}

fn draw_readonly_view(
    ui: &mut Ui,
    ctx: &egui::Context,
    ql: &QuickLookState,
    t: &QuickLookPalette,
) {
    ScrollArea::both()
        .id_salt("ql_ro_scroll")
        .scroll_bar_visibility(ScrollBarVisibility::AlwaysVisible)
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
                    draw_pill(
                        ui,
                        &format!("{format} · {lines} lines"),
                        t.elevated_bg,
                        t.cyan,
                    );
                    if *truncated {
                        draw_pill(ui, "TRUNCATED", t.elevated_bg, t.amber);
                    }
                    if ui.small_button("Copy Text").clicked() {
                        ctx.copy_text(content.clone());
                    }
                });
                ui.add_space(6.0);
                let is_tabular = matches!(format.as_str(), "XLSX" | "ODS");
                let label = egui::Label::new(
                    RichText::new(content.as_str())
                        .monospace()
                        .size(12.5)
                        .color(t.text),
                )
                .selectable(true);
                ui.add(if is_tabular { label } else { label.wrap() });
            }
            PreviewData::Image { .. }
            | PreviewData::Video { .. }
            | PreviewData::Pdf { .. }
            | PreviewData::Cancelled => {}
        });
}
