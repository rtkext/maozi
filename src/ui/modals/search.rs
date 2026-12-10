use super::{ModalCtx, draw_terminal_modal_chrome};
use crate::{
    state::{AppEvent, HistoryOp, SearchMode},
    ui::widgets::draw_pill,
};
use eframe::egui::{
    self, Align, Color32, CornerRadius, FontId, Frame, Key, Layout, Margin, Pos2, RichText,
    ScrollArea, Sense, Stroke, Ui,
};
use maozi_preview::{SearchResult, search_files, yazi_smart_tokens_match};
use std::path::PathBuf;

fn terminal_input_box(
    ui: &mut Ui,
    t: &crate::ui::theme_bridge::UiTheme,
    width: f32,
    buf: &mut String,
    hint: &str,
    font_size: f32,
    focus_requested: &mut bool,
) -> egui::Response {
    Frame::new()
        .fill(t.panel_bg)
        .stroke(Stroke::new(1.0, t.border_strong))
        .corner_radius(CornerRadius::same(6))
        .inner_margin(Margin::symmetric(8, 5))
        .show(ui, |ui| {
            let resp = ui.add(
                egui::TextEdit::singleline(buf)
                    .desired_width(width)
                    .frame(Frame::NONE)
                    .hint_text(hint)
                    .font(FontId::monospace(font_size)),
            );
            if *focus_requested {
                resp.request_focus();
                *focus_requested = false;
            }
            resp
        })
        .inner
}

fn terminal_selectable_row(
    ui: &mut Ui,
    t: &crate::ui::theme_bridge::UiTheme,
    selected: bool,
    primary_text: &str,
    primary_color: Color32,
    badge: Option<(&str, Color32)>,
    trailing: Option<&str>,
) -> egui::Response {
    let bg = if selected { t.selected_row_bg } else { Color32::TRANSPARENT };
    let resp = Frame::new()
        .fill(bg)
        .stroke(if selected {
            Stroke::new(1.0, t.border_strong)
        } else {
            Stroke::NONE
        })
        .corner_radius(CornerRadius::same(5))
        .inner_margin(Margin::symmetric(8, 4))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                if let Some((tag, col)) = badge {
                    draw_pill(ui, tag, t.elevated_bg, col);
                }
                ui.label(
                    RichText::new(primary_text)
                        .monospace()
                        .size(11.5)
                        .color(primary_color),
                );
                if let Some(right) = trailing {
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(
                            RichText::new(right)
                                .monospace()
                                .size(10.5)
                                .color(t.text_muted),
                        );
                    });
                }
            });
        })
        .response
        .interact(Sense::click());
    if selected {
        let r = resp.rect;
        ui.painter().line_segment(
            [Pos2::new(r.left() + 1.5, r.top() + 4.0), Pos2::new(r.left() + 1.5, r.bottom() - 4.0)],
            Stroke::new(2.5, t.accent),
        );
    } else if resp.hovered() {
        ui.painter().rect_stroke(
            resp.rect,
            CornerRadius::same(5),
            Stroke::new(1.0, t.border),
            egui::StrokeKind::Inside,
        );
    }
    resp
}

/// Renders the incremental in-directory find modal (`/` and `?`).
pub(super) fn draw_find(
    mc: &mut ModalCtx<'_>,
    ui: &mut Ui,
    query: &mut String,
    previous: bool,
    focus_requested: &mut bool,
) {
    let title = if previous { "Find Backward" } else { "Find Forward" };
    let subtitle = "smart-case · * ? · ^ $ · |";
    draw_terminal_modal_chrome(
        mc,
        ui,
        "FIND",
        title,
        subtitle,
        "[n / N] Match  ·  [Enter] Jump  ·  [Esc] Close",
        |mc, ui| {
            let t = mc.theme;
            let resp = terminal_input_box(
                ui,
                t,
                ui.available_width() - 16.0,
                query,
                "Pattern in current folder…",
                12.5,
                focus_requested,
            );
            let submitted = resp.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
            if resp.changed() && !query.trim().is_empty() {
                mc.app.nav_input.last_find_query = query.clone();
                mc.app.nav_input.last_find_prev = previous;
                mc.app.jump_to_find_match(query, previous, false, mc.ctx);
            }
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                if ui
                    .add(
                        egui::Button::new(RichText::new("Prev (N)").monospace().size(11.0))
                            .fill(t.elevated_bg)
                            .stroke(Stroke::new(1.0, t.border))
                            .corner_radius(CornerRadius::same(4)),
                    )
                    .clicked()
                    && !query.trim().is_empty()
                {
                    mc.app.nav_input.last_find_query = query.clone();
                    mc.app.jump_to_find_match(query, true, true, mc.ctx);
                }
                if (ui
                    .add(
                        egui::Button::new(
                            RichText::new("Next (n)")
                                .monospace()
                                .size(11.0)
                                .color(t.accent_ink),
                        )
                        .fill(t.accent)
                        .corner_radius(CornerRadius::same(4)),
                    )
                    .clicked()
                    || submitted)
                    && !query.trim().is_empty()
                {
                    mc.app.nav_input.last_find_query = query.clone();
                    mc.app.nav_input.last_find_prev = previous;
                    mc.app
                        .jump_to_find_match(query, previous, submitted, mc.ctx);
                    if submitted {
                        *mc.close_win = true;
                    }
                }
            });
        },
    );
}

/// Renders the Zoxide directory jump modal (`z`).
#[expect(clippy::too_many_arguments)]
pub(super) fn draw_zoxide(
    mc: &mut ModalCtx<'_>,
    ui: &mut Ui,
    filter: &mut String,
    entries: &[String],
    loading: bool,
    error: Option<&str>,
    selected_idx: &mut usize,
    focus_requested: &mut bool,
) {
    draw_terminal_modal_chrome(
        mc,
        ui,
        "ZOXIDE",
        "Jump to Directory",
        "smart-case multi-token",
        "[↑↓] Select  ·  [Enter] Browse  ·  [Esc] Close",
        |mc, ui| {
            let t = mc.theme;
            let _ = terminal_input_box(
                ui,
                t,
                ui.available_width() - 16.0,
                filter,
                "Filter zoxide directories…",
                12.5,
                focus_requested,
            );
            let matches: Vec<&String> = entries
                .iter()
                .filter(|p| yazi_smart_tokens_match(p, filter))
                .take(150)
                .collect();

            update_list_selection(ui, selected_idx, matches.len());

            if ui.input(|i| i.key_pressed(Key::Enter))
                && let Some(target) = matches.get(*selected_idx)
            {
                mc.app
                    .browse_pane(mc.pane_id, Some((*target).clone()), HistoryOp::Push, mc.ctx);
                *mc.close_win = true;
            }

            if loading {
                ui.label(RichText::new("Querying zoxide…").monospace().size(11.5).color(t.text_dim));
            } else if let Some(err) = error {
                ui.label(RichText::new(err).monospace().size(11.5).color(t.red));
            } else {
                ui.label(
                    RichText::new(format!("{} / {} directories", matches.len(), entries.len()))
                        .monospace()
                        .size(10.5)
                        .color(t.text_muted),
                );
                let mut jump = None;
                ScrollArea::vertical().max_height(300.0).show(ui, |ui| {
                    for (idx, path) in matches.iter().enumerate() {
                        let is_sel = idx == *selected_idx;
                        if terminal_selectable_row(
                            ui,
                            t,
                            is_sel,
                            path.as_str(),
                            t.cyan,
                            Some(("DIR", t.accent)),
                            None,
                        )
                        .clicked()
                        {
                            jump = Some((*path).clone());
                        }
                    }
                });
                if let Some(target) = jump {
                    mc.app
                        .browse_pane(mc.pane_id, Some(target), HistoryOp::Push, mc.ctx);
                    *mc.close_win = true;
                }
            }
        },
    );
}

/// Renders the fuzzy file finder modal (`Z`).
#[expect(clippy::too_many_arguments)]
pub(super) fn draw_fzf(
    mc: &mut ModalCtx<'_>,
    ui: &mut Ui,
    query: &mut String,
    entries: &[SearchResult],
    loading: bool,
    error: Option<&str>,
    selected_idx: &mut usize,
    focus_requested: &mut bool,
) {
    let show_hidden = mc.app.workspace.panes[mc.pane_id]
        .snapshot
        .as_ref()
        .is_some_and(|s| s.pref.show_hidden);
    let sub = if show_hidden {
        "hidden: on · smart-case"
    } else {
        "hidden: off · smart-case"
    };
    draw_terminal_modal_chrome(
        mc,
        ui,
        "FZF",
        "Fuzzy File Finder",
        sub,
        "[↑↓] Select  ·  [Enter] Reveal  ·  [Esc] Close",
        |mc, ui| {
            let t = mc.theme;
            let _ = terminal_input_box(
                ui,
                t,
                ui.available_width() - 16.0,
                query,
                "Fuzzy find files in directory…",
                12.5,
                focus_requested,
            );
            let mut matches: Vec<&SearchResult> = entries
                .iter()
                .filter(|r| yazi_smart_tokens_match(&r.path, query))
                .collect();
            if !query.trim().is_empty() {
                matches.sort_by_key(|r| {
                    let name_hit = yazi_smart_tokens_match(&r.name, query);
                    (!name_hit, !r.dir, r.path.len())
                });
            }
            matches.truncate(200);

            update_list_selection(ui, selected_idx, matches.len());

            if ui.input(|i| i.key_pressed(Key::Enter))
                && let Some(hit) = matches.get(*selected_idx)
            {
                mc.app
                    .reveal_in_pane(mc.pane_id, PathBuf::from(&hit.path), mc.ctx);
                *mc.close_win = true;
            }

            if loading {
                ui.label(RichText::new("Scanning files…").monospace().size(11.5).color(t.text_dim));
            } else if let Some(err) = error {
                ui.label(RichText::new(err).monospace().size(11.5).color(t.red));
            } else {
                ui.label(
                    RichText::new(format!("{} / {} file(s)", matches.len(), entries.len()))
                        .monospace()
                        .size(10.5)
                        .color(t.text_muted),
                );
                let mut jump = None;
                ScrollArea::vertical().max_height(300.0).show(ui, |ui| {
                    for (idx, hit) in matches.iter().enumerate() {
                        let is_sel = idx == *selected_idx;
                        let badge = if hit.dir { ("DIR", t.cyan) } else { ("FILE", t.blue) };
                        if terminal_selectable_row(
                            ui,
                            t,
                            is_sel,
                            &hit.path,
                            if hit.dir { t.cyan } else { t.text },
                            Some(badge),
                            None,
                        )
                        .clicked()
                        {
                            jump = Some(hit.path.clone());
                        }
                    }
                });
                if let Some(target) = jump {
                    mc.app
                        .reveal_in_pane(mc.pane_id, PathBuf::from(target), mc.ctx);
                    *mc.close_win = true;
                }
            }
        },
    );
}

/// Renders the deep filename (`fd`) and content (`rg`) search modal.
#[expect(clippy::too_many_arguments)]
pub(super) fn draw_search(
    mc: &mut ModalCtx<'_>,
    ui: &mut Ui,
    query: &mut String,
    mode: &mut SearchMode,
    searching: &mut bool,
    results: &mut Vec<SearchResult>,
    error: &mut Option<String>,
    seq: &mut u64,
    focus_requested: &mut bool,
) {
    let show_hidden = mc.app.workspace.panes[mc.pane_id]
        .snapshot
        .as_ref()
        .is_some_and(|s| s.pref.show_hidden);
    let subtitle = format!(
        "{} · hidden: {} · smart-case",
        match mode {
            SearchMode::Name => "fd",
            SearchMode::Content => "rg",
        },
        if show_hidden { "on" } else { "off" }
    );
    draw_terminal_modal_chrome(
        mc,
        ui,
        "SEARCH",
        "Deep Search",
        &subtitle,
        "[Enter] Search  ·  Click result to jump  ·  [Esc] Close",
        |mc, ui| {
            let t = mc.theme;
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                let input_w = (ui.available_width() - 210.0).max(200.0);
                let resp = terminal_input_box(
                    ui,
                    t,
                    input_w,
                    query,
                    "Search pattern (regex / literal)…",
                    12.5,
                    focus_requested,
                );
                egui::ComboBox::from_id_salt("search_mode_combo")
                    .width(120.0)
                    .selected_text(
                        RichText::new(match mode {
                            SearchMode::Name => "Filename (fd)",
                            SearchMode::Content => "Content (rg)",
                        })
                        .monospace()
                        .size(11.0),
                    )
                    .show_ui(ui, |ui| {
                        ui.selectable_value(mode, SearchMode::Name, "Filename (fd)");
                        ui.selectable_value(mode, SearchMode::Content, "Content (rg)");
                    });
                let enter = resp.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
                if (ui
                    .add(
                        egui::Button::new(
                            RichText::new("Find")
                                .monospace()
                                .size(11.0)
                                .color(t.accent_ink),
                        )
                        .fill(t.accent)
                        .corner_radius(CornerRadius::same(4)),
                    )
                    .clicked()
                    || enter)
                    && !query.trim().is_empty()
                    && let Some(snap) = &mc.app.workspace.panes[mc.pane_id].snapshot
                {
                    *seq += 1;
                    *searching = true;
                    *error = None;
                    results.clear();
                    let dir = snap.cwd.clone();
                    let q = query.clone();
                    let m = match mode {
                        SearchMode::Name => "name",
                        SearchMode::Content => "content",
                    };
                    let hidden = snap.pref.show_hidden;
                    let cur_seq = *seq;
                    let tx = mc.app.tx.clone();
                    let ctx_clone = mc.ctx.clone();
                    mc.app.runtime.spawn(async move {
                        let res = search_files(&dir, &q, m, hidden)
                            .await
                            .map_err(|e| format!("{e:#}"));
                        let _ = tx.send(AppEvent::SearchResults {
                            seq: cur_seq,
                            result: res,
                        });
                        ctx_clone.request_repaint();
                    });
                }
            });

            if *searching {
                ui.label(RichText::new("Searching…").monospace().size(11.0).color(t.amber));
            } else if let Some(err) = error {
                ui.label(RichText::new(err.as_str()).monospace().size(11.0).color(t.red));
            } else {
                ui.label(
                    RichText::new(format!("{} result(s)", results.len()))
                        .monospace()
                        .size(10.5)
                        .color(t.text_muted),
                );
            }

            let mut jump_path: Option<String> = None;
            ScrollArea::vertical().max_height(300.0).show(ui, |ui| {
                for hit in results.iter() {
                    let badge = if hit.dir {
                        ("DIR", t.cyan)
                    } else if hit.line.is_some() {
                        ("LINE", t.amber)
                    } else {
                        ("FILE", t.blue)
                    };
                    let line_tag = hit.line.map(|ln| format!(":{ln}"));
                    let display = if let Some(ln) = &line_tag {
                        format!("{}{}", hit.name, ln)
                    } else {
                        hit.path.clone()
                    };
                    let trailing = hit.line.map(|_| hit.path.as_str());
                    if terminal_selectable_row(
                        ui,
                        t,
                        false,
                        &display,
                        if hit.dir { t.cyan } else { t.text_bright },
                        Some(badge),
                        trailing,
                    )
                    .clicked()
                    {
                        jump_path = Some(hit.path.clone());
                    }
                    if let Some(snip) = &hit.snippet {
                        ui.horizontal(|ui| {
                            ui.add_space(18.0);
                            ui.label(
                                RichText::new(snip)
                                    .monospace()
                                    .size(11.0)
                                    .color(t.text_dim),
                            );
                        });
                    }
                }
            });
            if let Some(path) = jump_path {
                mc.app
                    .reveal_in_pane(mc.pane_id, PathBuf::from(path), mc.ctx);
                *mc.close_win = true;
            }
        },
    );
}

fn update_list_selection(ui: &Ui, selected_idx: &mut usize, len: usize) {
    if len == 0 {
        *selected_idx = 0;
        return;
    }
    if ui.input(|i| i.key_pressed(Key::ArrowDown)) {
        *selected_idx = (*selected_idx + 1).min(len - 1);
    } else if ui.input(|i| i.key_pressed(Key::ArrowUp)) {
        *selected_idx = selected_idx.saturating_sub(1);
    }
    *selected_idx = (*selected_idx).min(len - 1);
}
