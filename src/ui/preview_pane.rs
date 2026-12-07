use crate::{
    app::GlazaApp,
    state::{HistoryOp, PreviewState},
    ui::{
        format::format_size,
        theme_bridge::{UiTheme, highlight_to_layout_job},
        widgets::{draw_hex_dump, meta_row, paint_entry_icon},
    },
};
use eframe::egui::{
    self, Align, FontId, Layout, Pos2, Rect, RichText, ScrollArea, Sense, Stroke, Ui, Vec2,
};
use glaza_platform::{open_with_default, reveal_in_finder};
use glaza_preview::{FileMetadata, PreviewData, format_hex_dump_text};
use glaza_yazi::Entry;
use std::path::{Path, PathBuf};

/// Renders the shared right-hand preview pane and optional bottom metadata section.
pub(crate) fn draw_shared_preview(
    app: &mut GlazaApp,
    parent_ui: &mut Ui,
    rect: Rect,
    ctx: &egui::Context,
) {
    let t = app.ui_theme.clone();
    let mut child_ui = parent_ui.new_child(egui::UiBuilder::new().max_rect(rect));
    child_ui.set_clip_rect(rect);

    let hovered = app.workspace.active_pane().hovered_entry().cloned();
    let Some(entry) = hovered else {
        child_ui.centered_and_justified(|ui| {
            ui.label(RichText::new("Nothing to preview").monospace().color(t.text_muted));
        });
        return;
    };

    let hdr_rect = Rect::from_min_size(rect.min, Vec2::new(rect.width(), 30.0));
    draw_preview_header(app, &mut child_ui, hdr_rect, &entry, &t, ctx);

    let total_body = Rect::from_min_max(Pos2::new(rect.left(), hdr_rect.bottom()), rect.max);
    let collapsed_meta_h = 24.0;
    let expanded_meta_h = (total_body.height() * 0.42)
        .clamp(170.0, 320.0)
        .min((total_body.height() - 80.0).max(0.0));
    let meta_h = if !app.preview.show_metadata {
        if total_body.height() >= 110.0 {
            collapsed_meta_h
        } else {
            0.0
        }
    } else if expanded_meta_h >= 120.0 {
        expanded_meta_h
    } else {
        0.0
    };
    let (body_rect, meta_rect_opt) = if meta_h > 0.0 {
        let content_b = Rect::from_min_max(
            total_body.min,
            Pos2::new(total_body.right(), total_body.bottom() - meta_h),
        );
        let meta_b = Rect::from_min_max(
            Pos2::new(total_body.left(), total_body.bottom() - meta_h),
            total_body.max,
        );
        (content_b, Some(meta_b))
    } else {
        (total_body, None)
    };

    let mut body_ui = child_ui.new_child(egui::UiBuilder::new().max_rect(body_rect));
    body_ui.set_clip_rect(body_rect);

    let scroll_delta = std::mem::take(&mut app.preview.scroll_delta);
    if scroll_delta.abs() > 0.1 {
        body_ui.scroll_with_delta(Vec2::new(0.0, -scroll_delta));
    }

    let word_wrap = app.preview.word_wrap;
    let active_meta = draw_preview_body(app, &mut body_ui, &entry, word_wrap, &t, ctx);

    if let Some(meta_rect) = meta_rect_opt {
        draw_metadata_section(app, &mut child_ui, meta_rect, &entry, active_meta.as_ref());
    }
}

fn draw_preview_header(
    app: &mut GlazaApp,
    child_ui: &mut Ui,
    hdr_rect: Rect,
    entry: &Entry,
    t: &UiTheme,
    ctx: &egui::Context,
) {
    child_ui.painter().rect_filled(hdr_rect, 0.0, t.panel_bg);
    child_ui.painter().line_segment(
        [
            Pos2::new(hdr_rect.left(), hdr_rect.bottom()),
            Pos2::new(hdr_rect.right(), hdr_rect.bottom()),
        ],
        Stroke::new(1.0, t.border),
    );

    let mut hdr_ui = child_ui.new_child(egui::UiBuilder::new().max_rect(hdr_rect));
    let mut copy_text_opt: Option<String> = None;
    let mut toggle_wrap = false;
    let mut open_err: Option<String> = None;
    let mut finder_err: Option<String> = None;
    let mut trigger_ql = false;
    let mut toggle_meta = false;

    hdr_ui.horizontal(|ui| {
        ui.add_space(8.0);
        ui.label(
            RichText::new(&entry.name)
                .monospace()
                .size(12.0)
                .strong()
                .color(t.text),
        );

        let meta_label = match &app.preview.state {
            PreviewState::Loaded { path, data, .. } if path == &entry.path => match data.as_ref() {
                PreviewData::Directory { total, .. } => format!("{total} items"),
                PreviewData::Text {
                    language,
                    lines,
                    total_bytes,
                    ..
                } => {
                    format!("{language} · {lines} lines · {}", format_size(*total_bytes))
                }
                PreviewData::Image {
                    orig_width,
                    orig_height,
                    total_bytes,
                    ..
                } => {
                    format!("{orig_width}×{orig_height} · {}", format_size(*total_bytes))
                }
                PreviewData::Video {
                    orig_width,
                    orig_height,
                    duration_text,
                    total_bytes,
                    ..
                } => {
                    if let Some(dur) = duration_text {
                        format!("{orig_width}×{orig_height} · {dur} · {}", format_size(*total_bytes))
                    } else {
                        format!("{orig_width}×{orig_height} · {}", format_size(*total_bytes))
                    }
                }
                PreviewData::Pdf {
                    page,
                    page_count,
                    orig_width,
                    orig_height,
                    total_bytes,
                    ..
                } => {
                    format!(
                        "PDF · p.{page}/{page_count} · {orig_width}×{orig_height} · {}",
                        format_size(*total_bytes)
                    )
                }
                PreviewData::Document {
                    format,
                    lines,
                    total_bytes,
                    ..
                } => {
                    format!("{format} · {lines} lines · {}", format_size(*total_bytes))
                }
                PreviewData::Archive {
                    format,
                    total_bytes,
                    ..
                } => {
                    format!("{} · {}", format.to_uppercase(), format_size(*total_bytes))
                }
                PreviewData::Binary {
                    mime, total_bytes, ..
                } => {
                    format!("{mime} · {}", format_size(*total_bytes))
                }
                PreviewData::Plugin {
                    plugin,
                    lines,
                    total_bytes,
                } => {
                    format!(
                        "plugin:{plugin} · {} lines · {}",
                        lines.len(),
                        format_size(*total_bytes)
                    )
                }
                PreviewData::Empty { message, .. } => message.clone(),
                PreviewData::Cancelled => "Loading…".to_owned(),
            },
            PreviewState::Loading { .. } | PreviewState::Loaded { .. } => "Loading…".to_owned(),
            _ => {
                if entry.dir {
                    "Directory".to_owned()
                } else {
                    format_size(entry.size)
                }
            }
        };
        ui.label(
            RichText::new(meta_label)
                .monospace()
                .size(11.0)
                .color(t.text_muted),
        );

        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.add_space(6.0);
            if ui.small_button("Finder").clicked()
                && let Err(e) = reveal_in_finder(&entry.path)
            {
                finder_err = Some(format!("{e:#}"));
            }
            if ui.small_button("Open").clicked()
                && let Err(e) = open_with_default(&entry.path)
            {
                open_err = Some(format!("{e:#}"));
            }
            if ui
                .small_button("QL")
                .on_hover_text("Quick Look (Shift+Space)")
                .clicked()
            {
                trigger_ql = true;
            }
            let meta_btn = egui::Button::new(
                RichText::new("Meta").size(11.0).color(if app.preview.show_metadata {
                    t.accent
                } else {
                    t.text_muted
                }),
            )
            .small();
            if ui
                .add(meta_btn)
                .on_hover_text("Toggle metadata section")
                .clicked()
            {
                toggle_meta = true;
            }
            if let PreviewState::Loaded { path, data, .. } = &app.preview.state
                && path == &entry.path
            {
                match data.as_ref() {
                    PreviewData::Text { content, .. } => {
                        if ui.small_button("Copy").clicked() {
                            copy_text_opt = Some(content.clone());
                        }
                        let wrap_btn = egui::Button::new(
                            RichText::new("Wrap").size(11.0).color(if app.preview.word_wrap {
                                t.accent
                            } else {
                                t.text
                            }),
                        )
                        .small();
                        if ui.add(wrap_btn).clicked() {
                            toggle_wrap = true;
                        }
                    }
                    PreviewData::Plugin { lines, .. } if ui.small_button("Copy").clicked() => {
                        copy_text_opt = Some(lines.join("\n"));
                    }
                    PreviewData::Document { content, .. } if ui.small_button("Copy").clicked() => {
                        copy_text_opt = Some(content.clone());
                    }
                    PreviewData::Binary { bytes, .. }
                        if !bytes.is_empty() && ui.small_button("Copy Hex").clicked() =>
                    {
                        copy_text_opt = Some(format_hex_dump_text(bytes));
                    }
                    _ => {}
                }
            }
        });
    });

    if let Some(err) = finder_err {
        app.show_toast(err, true);
    }
    if let Some(err) = open_err {
        app.show_toast(err, true);
    }
    if trigger_ql {
        app.trigger_quick_look(ctx);
    }
    if let Some(content) = copy_text_opt {
        ctx.copy_text(content);
        app.show_toast("Copied file contents", false);
    }
    if toggle_wrap {
        app.preview.word_wrap = !app.preview.word_wrap;
    }
    if toggle_meta {
        app.preview.show_metadata = !app.preview.show_metadata;
        app.glaza_config.ui.show_metadata = Some(app.preview.show_metadata);
        app.glaza_config.save_config_toml();
        app.ensure_preview_metadata(entry, ctx);
    }
}

fn draw_preview_body(
    app: &mut GlazaApp,
    body_ui: &mut Ui,
    entry: &Entry,
    word_wrap: bool,
    t: &UiTheme,
    ctx: &egui::Context,
) -> Option<FileMetadata> {
    let mut active_meta: Option<FileMetadata> = None;
    let mut dir_nav: Option<(String, bool)> = None;

    match &mut app.preview.state {
        PreviewState::Idle => {}
        PreviewState::Loading { metadata, .. } => {
            active_meta = metadata.clone();
            body_ui.centered_and_justified(|ui| {
                ui.label(RichText::new("Loading preview…").monospace().color(t.text_muted));
            });
        }
        PreviewState::Error(err) => {
            let msg = err.clone();
            body_ui.centered_and_justified(|ui| {
                ui.label(RichText::new(msg).monospace().color(t.red));
            });
        }
        PreviewState::Loaded {
            path,
            metadata,
            ..
        } if path != &entry.path => {
            let _ = metadata;
            body_ui.centered_and_justified(|ui| {
                ui.label(RichText::new("Loading preview…").monospace().color(t.text_muted));
            });
        }
        PreviewState::Loaded {
            data,
            texture,
            rendered_lines,
            lines_cache,
            metadata,
            ..
        } => {
            active_meta = metadata.clone();
            match data.as_ref() {
                PreviewData::Directory {
                    items,
                    total,
                    truncated,
                    ..
                } => {
                    if *truncated {
                        body_ui.label(
                            RichText::new(format!(
                                "Showing first {} of {total} entries",
                                items.len()
                            ))
                            .monospace()
                            .size(11.0)
                            .color(t.amber),
                        );
                    }
                    if items.is_empty() {
                        body_ui.centered_and_justified(|ui| {
                            ui.label(RichText::new("Empty folder").monospace().color(t.text_muted));
                        });
                    } else {
                        let row_h = 22.0;
                        ScrollArea::vertical()
                            .id_salt("preview_dir_scroll")
                            .auto_shrink([false, false])
                            .show_rows(body_ui, row_h, items.len(), |ui, range| {
                                for idx in range {
                                    let item = &items[idx];
                                    let (r, resp) = ui.allocate_exact_size(
                                        Vec2::new(ui.available_width(), row_h),
                                        Sense::click(),
                                    );
                                    if resp.hovered() {
                                        ui.painter().rect_filled(r, 3.0, t.row_hover_bg);
                                    }
                                    let col = if item.dir {
                                        t.blue
                                    } else if item.hidden {
                                        t.text_dim
                                    } else {
                                        t.text
                                    };
                                    paint_entry_icon(
                                        ui.painter(),
                                        Pos2::new(r.left() + 14.0, r.center().y),
                                        item.dir,
                                        false,
                                        &item.name,
                                        col,
                                        t,
                                    );
                                    ui.painter().text(
                                        Pos2::new(r.left() + 26.0, r.center().y),
                                        egui::Align2::LEFT_CENTER,
                                        &item.name,
                                        FontId::monospace(12.0),
                                        col,
                                    );
                                    if !item.dir {
                                        ui.painter().text(
                                            Pos2::new(r.right() - 8.0, r.center().y),
                                            egui::Align2::RIGHT_CENTER,
                                            format_size(item.size),
                                            FontId::monospace(11.0),
                                            t.text_muted,
                                        );
                                    }
                                    if resp.double_clicked() {
                                        dir_nav = Some((item.path.clone(), item.dir));
                                    }
                                }
                            });
                    }
                }
                PreviewData::Text {
                    language,
                    total_bytes,
                    truncated,
                    ..
                } => {
                    if *truncated {
                        body_ui.label(
                            RichText::new(format!(
                                "Preview truncated ({} total)",
                                format_size(*total_bytes)
                            ))
                            .monospace()
                            .size(11.0)
                            .color(t.amber),
                        );
                    }
                    let shown = (*rendered_lines).min(lines_cache.len());
                    let font = FontId::monospace(t.mono_size);
                    let row_h = 18.0;
                    let lang = language.clone();

                    ScrollArea::both()
                        .id_salt("preview_text_scroll")
                        .auto_shrink([false, false])
                        .show_rows(
                            body_ui,
                            row_h,
                            shown + usize::from(shown < lines_cache.len()),
                            |ui, range| {
                                for idx in range {
                                    if idx == shown {
                                        if ui
                                            .button(format!(
                                                "Show more lines ({} remaining)",
                                                lines_cache.len() - shown
                                            ))
                                            .clicked()
                                        {
                                            *rendered_lines =
                                                (*rendered_lines + 600).min(lines_cache.len());
                                        }
                                        continue;
                                    }
                                    ui.horizontal(|ui| {
                                        ui.add_space(4.0);
                                        ui.add_sized(
                                            [42.0, row_h],
                                            egui::Label::new(
                                                RichText::new(format!("{:>4}", idx + 1))
                                                    .monospace()
                                                    .size(11.0)
                                                    .color(t.text_muted),
                                            ),
                                        );
                                        let mut job = highlight_to_layout_job(
                                            &lines_cache[idx],
                                            &lang,
                                            &font,
                                            &t.syntax,
                                        );
                                        if word_wrap {
                                            job.wrap.max_width = ui.available_width().max(120.0);
                                        }
                                        ui.add(egui::Label::new(job).selectable(true));
                                    });
                                }
                            },
                        );
                }
                PreviewData::Image {
                    mime,
                    total_bytes,
                    orig_width,
                    orig_height,
                    ..
                } => {
                    draw_raster_preview(
                        body_ui,
                        texture.as_ref(),
                        &format!(
                            "{orig_width} × {orig_height} px · {mime} · {}",
                            format_size(*total_bytes)
                        ),
                        t,
                    );
                }
                PreviewData::Video {
                    mime,
                    codec,
                    duration_text,
                    total_bytes,
                    orig_width,
                    orig_height,
                    ..
                } => {
                    let mut parts = vec![format!("{orig_width} × {orig_height} px")];
                    if let Some(dur) = duration_text {
                        parts.push(dur.clone());
                    }
                    if let Some(c) = codec {
                        parts.push(c.to_uppercase());
                    }
                    parts.push(mime.clone());
                    parts.push(format_size(*total_bytes));
                    draw_raster_preview(
                        body_ui,
                        texture.as_ref(),
                        &format!("First frame · {}", parts.join(" · ")),
                        t,
                    );
                }
                PreviewData::Pdf {
                    page,
                    page_count,
                    total_bytes,
                    orig_width,
                    orig_height,
                    ..
                } => {
                    draw_raster_preview(
                        body_ui,
                        texture.as_ref(),
                        &format!(
                            "Page {page} of {page_count} · {orig_width}×{orig_height} pt · {}",
                            format_size(*total_bytes)
                        ),
                        t,
                    );
                }
                PreviewData::Document {
                    format,
                    total_bytes,
                    truncated,
                    ..
                } => {
                    body_ui.horizontal(|ui| {
                        ui.add_space(8.0);
                        ui.label(
                            RichText::new(format!("{format} DOCUMENT · {}", format_size(*total_bytes)))
                                .monospace()
                                .size(10.5)
                                .strong()
                                .color(t.cyan),
                        );
                        if *truncated {
                            ui.label(
                                RichText::new("(truncated)")
                                    .monospace()
                                    .size(10.5)
                                    .color(t.amber),
                            );
                        }
                    });
                    let shown = (*rendered_lines).min(lines_cache.len());
                    let row_h = 18.0;
                    ScrollArea::both()
                        .id_salt("preview_office_doc_scroll")
                        .auto_shrink([false, false])
                        .show_rows(body_ui, row_h, shown, |ui, range| {
                            for idx in range {
                                ui.horizontal(|ui| {
                                    ui.add_space(8.0);
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(&lines_cache[idx])
                                                .monospace()
                                                .size(t.mono_size)
                                                .color(t.text),
                                        )
                                        .selectable(true),
                                    );
                                });
                            }
                        });
                }
                PreviewData::Archive {
                    format,
                    entries,
                    total_bytes,
                    truncated,
                    ..
                } => {
                    if *truncated {
                        body_ui.label(
                            RichText::new(format!(
                                "Showing first {} {} entries ({})",
                                entries.len(),
                                format.to_uppercase(),
                                format_size(*total_bytes)
                            ))
                            .monospace()
                            .size(11.0)
                            .color(t.amber),
                        );
                    }
                    ScrollArea::vertical()
                        .id_salt("preview_archive_scroll")
                        .auto_shrink([false, false])
                        .show_rows(body_ui, 20.0, entries.len(), |ui, range| {
                            for idx in range {
                                ui.label(
                                    RichText::new(&entries[idx])
                                        .monospace()
                                        .size(12.0)
                                        .color(t.text_dim),
                                );
                            }
                        });
                }
                PreviewData::Plugin { plugin, lines, .. } => {
                    body_ui.horizontal(|ui| {
                        ui.add_space(8.0);
                        ui.label(
                            RichText::new(format!("YAZI PLUGIN · {plugin}"))
                                .monospace()
                                .size(10.5)
                                .strong()
                                .color(t.cyan),
                        );
                    });
                    let row_h = 18.0;
                    ScrollArea::both()
                        .id_salt("preview_plugin_scroll")
                        .auto_shrink([false, false])
                        .show_rows(body_ui, row_h, lines.len(), |ui, range| {
                            for idx in range {
                                ui.horizontal(|ui| {
                                    ui.add_space(8.0);
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(&lines[idx])
                                                .monospace()
                                                .size(t.mono_size)
                                                .color(t.text),
                                        )
                                        .selectable(true),
                                    );
                                });
                            }
                        });
                }
                PreviewData::Empty { message, .. } => {
                    let msg = message.clone();
                    body_ui.centered_and_justified(|ui| {
                        ui.label(RichText::new(msg).monospace().color(t.text_muted));
                    });
                }
                PreviewData::Cancelled => {}
                PreviewData::Binary {
                    mime,
                    description,
                    total_bytes,
                    bytes,
                    ..
                } => {
                    body_ui.horizontal(|ui| {
                        ui.add_space(6.0);
                        ui.label(
                            RichText::new(format!("{description} · {mime}"))
                                .monospace()
                                .size(11.0)
                                .color(t.text_dim),
                        );
                    });
                    body_ui.add_space(4.0);
                    draw_hex_dump(
                        body_ui,
                        "preview_binary_hex_scroll",
                        bytes,
                        *total_bytes,
                        t.mono_size,
                        t,
                    );
                }
            }
        }
    }

    if let Some((path, is_dir)) = dir_nav {
        let pane_id = app.workspace.active_pane;
        if is_dir {
            app.browse_pane(pane_id, Some(path), HistoryOp::Push, ctx);
        } else {
            app.reveal_in_pane(pane_id, PathBuf::from(path), ctx);
        }
    }

    active_meta
}

/// Renders the bottom file/folder metadata section in the preview pane.
pub(crate) fn draw_metadata_section(
    app: &mut GlazaApp,
    parent_ui: &mut Ui,
    rect: Rect,
    entry: &Entry,
    meta: Option<&FileMetadata>,
) {
    let t = app.ui_theme.clone();
    let mut ui = parent_ui.new_child(egui::UiBuilder::new().max_rect(rect));
    ui.set_clip_rect(rect);
    ui.painter().rect_filled(rect, 0.0, t.bg);
    ui.painter().line_segment(
        [
            Pos2::new(rect.left(), rect.top()),
            Pos2::new(rect.right(), rect.top()),
        ],
        Stroke::new(1.0, t.border),
    );

    let expanded = app.preview.show_metadata;
    let pad = 12.0;
    let inner = rect.shrink2(Vec2::new(pad, if expanded { 6.0 } else { 3.0 }));
    let mut inner_ui = ui.new_child(egui::UiBuilder::new().max_rect(inner));
    let mut toggle_clicked = false;

    inner_ui.horizontal(|ui| {
        let heading = if !expanded {
            "▶ METADATA"
        } else if meta.is_some_and(|m| !m.image_rows.is_empty()) {
            "▼ IMAGE & FILE"
        } else if meta.is_some_and(|m| !m.video_rows.is_empty()) {
            "▼ VIDEO & FILE"
        } else if meta.is_some_and(|m| !m.document_rows.is_empty()) {
            "▼ DOCUMENT & FILE"
        } else if meta.is_some_and(|m| !m.disk_image_rows.is_empty()) {
            "▼ DISK IMAGE & FILE"
        } else if entry.dir {
            "▼ FOLDER"
        } else {
            "▼ FILE"
        };
        if ui
            .add(
                egui::Button::new(
                    RichText::new(heading)
                        .monospace()
                        .size(10.5)
                        .strong()
                        .color(t.text_muted),
                )
                .frame(false),
            )
            .on_hover_text(if expanded {
                "Collapse metadata"
            } else {
                "Expand metadata"
            })
            .clicked()
        {
            toggle_clicked = true;
        }
        let avail = ui.available_rect_before_wrap();
        if avail.width() > 8.0 {
            let y = avail.center().y;
            ui.painter().line_segment(
                [Pos2::new(avail.left() + 6.0, y), Pos2::new(avail.right(), y)],
                Stroke::new(1.0, t.border),
            );
        }
    });

    if toggle_clicked {
        app.preview.show_metadata = !app.preview.show_metadata;
        app.glaza_config.ui.show_metadata = Some(app.preview.show_metadata);
        app.glaza_config.save_config_toml();
        app.ensure_preview_metadata(entry, inner_ui.ctx());
        return;
    }
    if !expanded {
        return;
    }

    inner_ui.add_space(4.0);

    let label_w = (inner.width() * 0.36).clamp(115.0, 210.0);
    let fallback_kind = if entry.dir {
        "Folder".to_owned()
    } else {
        Path::new(&entry.name)
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("file")
            .to_owned()
    };
    let fallback_perms = entry
        .perm
        .as_deref()
        .map(|p| {
            p.strip_prefix(['-', 'd', 'l', 'c', 'b', 'p', 's'])
                .unwrap_or(p)
        })
        .unwrap_or("—");

    let kind = meta.map_or(fallback_kind.as_str(), |m| m.kind.as_str());
    let size_text = meta.map_or_else(
        || {
            if entry.dir {
                "—".to_owned()
            } else {
                format_size(entry.size)
            }
        },
        |m| m.size_text.clone(),
    );
    let created = meta.map_or("—", |m| m.created.as_str());
    let modified = meta.map_or("—", |m| m.modified.as_str());
    let path_str = meta.map_or(entry.path.as_str(), |m| m.path.as_str());
    let perms = meta.map_or(fallback_perms, |m| m.perms.as_str());

    let mut open_from_meta = false;
    ScrollArea::vertical()
        .id_salt("preview_meta_scroll")
        .auto_shrink([false, false])
        .show(&mut inner_ui, |ui| {
            if let Some(m) = meta {
                draw_meta_kv_subsection(
                    ui,
                    "preview_meta_image_grid",
                    "IMAGE",
                    label_w,
                    &m.image_rows,
                    &t,
                );
                draw_meta_kv_subsection(
                    ui,
                    "preview_meta_video_grid",
                    "VIDEO",
                    label_w,
                    &m.video_rows,
                    &t,
                );
                draw_meta_kv_subsection(
                    ui,
                    "preview_meta_document_grid",
                    "DOCUMENT",
                    label_w,
                    &m.document_rows,
                    &t,
                );
                draw_meta_kv_subsection(
                    ui,
                    "preview_meta_disk_grid",
                    "DISK IMAGE",
                    label_w,
                    &m.disk_image_rows,
                    &t,
                );
            }
            if meta.is_some_and(|m| {
                !m.image_rows.is_empty()
                    || !m.video_rows.is_empty()
                    || !m.document_rows.is_empty()
                    || !m.disk_image_rows.is_empty()
            }) {
                draw_meta_subsection_divider(ui, if entry.dir { "FOLDER" } else { "FILE" }, &t);
                ui.add_space(2.0);
            }
            egui::Grid::new("preview_meta_grid")
                .num_columns(2)
                .spacing([12.0, 3.0])
                .min_col_width(label_w)
                .show(ui, |ui| {
                    meta_row(ui, label_w, "KIND", kind, &t);
                    meta_row(ui, label_w, "SIZE", &size_text, &t);
                    meta_row(ui, label_w, "CREATED", created, &t);
                    meta_row(ui, label_w, "MODIFIED", modified, &t);
                    meta_row(ui, label_w, "PATH", path_str, &t);
                    meta_row(ui, label_w, "PERMS", perms, &t);
                    if let Some(m) = meta
                        && let Some(app_name) = &m.opens_with
                    {
                        ui.allocate_ui_with_layout(
                            Vec2::new(label_w, 16.0),
                            Layout::left_to_right(Align::Center),
                            |ui| {
                                ui.add(
                                    egui::Label::new(
                                        RichText::new("OPENS WITH")
                                            .monospace()
                                            .size(11.0)
                                            .color(t.text_muted),
                                    )
                                    .truncate(),
                                );
                            },
                        );
                        ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                            if ui
                                .add(
                                    egui::Button::new(
                                        RichText::new(format!("{app_name}  >"))
                                            .size(12.0)
                                            .color(t.text),
                                    )
                                    .frame(false),
                                )
                                .clicked()
                            {
                                open_from_meta = true;
                            }
                        });
                        ui.end_row();
                    }
                    if let Some(m) = meta
                        && let Some(sum) = &m.checksum
                    {
                        meta_row(ui, label_w, "CHECKSUM", sum, &t);
                    }
                });
        });

    if open_from_meta {
        app.open_with_modal(entry);
    }
}

fn draw_raster_preview(
    body_ui: &mut Ui,
    texture: Option<&eframe::egui::TextureHandle>,
    caption: &str,
    t: &UiTheme,
) {
    if let Some(tex) = texture {
        body_ui.vertical_centered(|ui| {
            ui.add_space(12.0);
            let avail = ui.available_size() - Vec2::new(20.0, 44.0);
            let max_side = avail.max(Vec2::splat(64.0));
            let img = egui::Image::new(tex)
                .max_size(max_side)
                .maintain_aspect_ratio(true)
                .corner_radius(6.0);
            ui.add(img);
            ui.add_space(6.0);
            ui.label(RichText::new(caption).monospace().size(11.5).color(t.text_dim));
        });
    }
}

fn draw_meta_kv_subsection(
    ui: &mut Ui,
    grid_id: &str,
    title: &str,
    label_w: f32,
    rows: &[(String, String)],
    t: &UiTheme,
) {
    if rows.is_empty() {
        return;
    }
    draw_meta_subsection_divider(ui, title, t);
    ui.add_space(2.0);
    egui::Grid::new(grid_id)
        .num_columns(2)
        .spacing([12.0, 3.0])
        .min_col_width(label_w)
        .show(ui, |ui| {
            for (k, v) in rows {
                meta_row(ui, label_w, k, v, t);
            }
        });
    ui.add_space(6.0);
}

fn draw_meta_subsection_divider(ui: &mut Ui, title: &str, t: &UiTheme) {
    ui.horizontal(|ui| {
        ui.label(
            RichText::new(title)
                .monospace()
                .size(10.5)
                .strong()
                .color(t.text_muted),
        );
        let avail = ui.available_rect_before_wrap();
        if avail.width() > 8.0 {
            let y = avail.center().y;
            ui.painter().line_segment(
                [Pos2::new(avail.left() + 6.0, y), Pos2::new(avail.right(), y)],
                Stroke::new(1.0, t.border),
            );
        }
    });
}

#[cfg(test)]
mod tests {
    use super::draw_metadata_section;
    use crate::app::GlazaApp;
    use eframe::egui::{self, Event, Modifiers, PointerButton, Pos2, RawInput, Rect, Vec2};
    use glaza_preview::FileMetadata;
    use glaza_yazi::Entry;
    use glaza_yazi_config::{GlazaConfig, YaziConfig};
    use std::sync::Arc;

    #[test]
    fn metadata_section_renders_image_and_disk_sections_and_toggles_cleanly() {
        let ctx = egui::Context::default();
        let runtime = Arc::new(
            tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .unwrap(),
        );
        let mut app = GlazaApp::from_loaded(
            &ctx,
            runtime,
            None,
            YaziConfig::default(),
            GlazaConfig::default(),
        );
        let entry = Entry {
            name: "photo.heic".to_owned(),
            path: "/tmp/photo.heic".to_owned(),
            dir: false,
            hidden: false,
            link: false,
            link_to: None,
            exec: false,
            size: 1024,
            mtime: None,
            btime: None,
            perm: None,
            owner: None,
            badge: None,
        };
        let meta = FileMetadata {
            kind: "heic".to_owned(),
            size_text: "1.0KB".to_owned(),
            created: "07.06.2026".to_owned(),
            modified: "07.06.2026".to_owned(),
            path: "/tmp/photo.heic".to_owned(),
            perms: "rw-r--r--".to_owned(),
            opens_with: None,
            checksum: None,
            image_rows: vec![
                ("DIMENSIONS".to_owned(), "4284×5712".to_owned()),
                ("ASPECT RATIO".to_owned(), "3:4".to_owned()),
            ],
            video_rows: Vec::new(),
            document_rows: Vec::new(),
            disk_image_rows: vec![("FORMAT".to_owned(), "UDZO".to_owned())],
        };
        let rect = Rect::from_min_size(Pos2::ZERO, Vec2::new(420.0, 240.0));
        assert!(app.preview.show_metadata);

        // Render expanded and click toggle header at top-left `(24, 12)` to collapse.
        let run = |app: &mut GlazaApp, events: Vec<Event>| {
            let input = RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(500.0, 300.0))),
                events,
                ..Default::default()
            };
            let mut out = ctx.run_ui(input, |ui| {
                draw_metadata_section(app, ui, rect, &entry, Some(&meta));
            });
            out.textures_delta.clear();
        };

        run(&mut app, Vec::new());
        let click_pos = Pos2::new(28.0, 12.0);
        run(&mut app, vec![Event::PointerMoved(click_pos)]);
        run(
            &mut app,
            vec![
                Event::PointerButton {
                    pos: click_pos,
                    button: PointerButton::Primary,
                    pressed: true,
                    modifiers: Modifiers::NONE,
                },
                Event::PointerButton {
                    pos: click_pos,
                    button: PointerButton::Primary,
                    pressed: false,
                    modifiers: Modifiers::NONE,
                },
            ],
        );
        assert!(!app.preview.show_metadata);

        // Click again on collapsed header to expand back.
        run(
            &mut app,
            vec![
                Event::PointerButton {
                    pos: click_pos,
                    button: PointerButton::Primary,
                    pressed: true,
                    modifiers: Modifiers::NONE,
                },
                Event::PointerButton {
                    pos: click_pos,
                    button: PointerButton::Primary,
                    pressed: false,
                    modifiers: Modifiers::NONE,
                },
            ],
        );
        assert!(app.preview.show_metadata);
    }
}
