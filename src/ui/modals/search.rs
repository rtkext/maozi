use super::ModalCtx;
use crate::state::{AppEvent, HistoryOp, SearchMode};
use eframe::egui::{self, FontId, Key, RichText, ScrollArea, Ui};
use glaza_preview::{SearchResult, search_files};
use std::path::PathBuf;

/// Renders the incremental in-directory find modal (`/` and `?`).
pub(super) fn draw_find(
    mc: &mut ModalCtx<'_>,
    ui: &mut Ui,
    query: &mut String,
    previous: bool,
    focus_requested: &mut bool,
) {
    let t = mc.theme;
    let dir_label = if previous {
        "Search upward (Shift+N / N)"
    } else {
        "Search downward (n / N)"
    };
    ui.label(RichText::new(dir_label).color(t.text_dim));
    let resp = ui.add(
        egui::TextEdit::singleline(query)
            .desired_width(f32::INFINITY)
            .hint_text("Filename pattern…")
            .font(FontId::monospace(13.0)),
    );
    if *focus_requested {
        resp.request_focus();
        *focus_requested = false;
    }
    let submitted = resp.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
    if resp.changed() && !query.trim().is_empty() {
        mc.app.nav_input.last_find_query = query.clone();
        mc.app.nav_input.last_find_prev = previous;
        mc.app.jump_to_find_match(query, previous, false, mc.ctx);
    }
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        if ui.button("Close").clicked() {
            *mc.close_win = true;
        }
        if ui.button("Prev (N)").clicked() && !query.trim().is_empty() {
            mc.app.nav_input.last_find_query = query.clone();
            mc.app.jump_to_find_match(query, true, true, mc.ctx);
        }
        if (ui.button("Next (n)").clicked() || submitted) && !query.trim().is_empty() {
            mc.app.nav_input.last_find_query = query.clone();
            mc.app.nav_input.last_find_prev = previous;
            mc.app
                .jump_to_find_match(query, previous, submitted, mc.ctx);
            if submitted {
                *mc.close_win = true;
            }
        }
    });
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
    let t = mc.theme;
    let resp = ui.add(
        egui::TextEdit::singleline(filter)
            .desired_width(f32::INFINITY)
            .hint_text("Filter zoxide directories…")
            .font(FontId::monospace(12.5)),
    );
    if *focus_requested {
        resp.request_focus();
        *focus_requested = false;
    }
    let tokens: Vec<String> = filter
        .split_whitespace()
        .map(str::to_ascii_lowercase)
        .collect();
    let matches: Vec<&String> = entries
        .iter()
        .filter(|p| {
            let lower = p.to_ascii_lowercase();
            tokens.iter().all(|tok| lower.contains(tok))
        })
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
        ui.label(RichText::new("Querying zoxide…").color(t.text_dim));
    } else if let Some(err) = error {
        ui.label(RichText::new(err).color(t.red));
    } else {
        let mut jump = None;
        ScrollArea::vertical().max_height(320.0).show(ui, |ui| {
            for (idx, path) in matches.iter().enumerate() {
                let is_sel = idx == *selected_idx;
                if ui
                    .selectable_label(
                        is_sel,
                        RichText::new(path.as_str())
                            .monospace()
                            .size(12.0)
                            .color(t.cyan),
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
    let t = mc.theme;
    let resp = ui.add(
        egui::TextEdit::singleline(query)
            .desired_width(f32::INFINITY)
            .hint_text("Fuzzy find files in directory…")
            .font(FontId::monospace(12.5)),
    );
    if *focus_requested {
        resp.request_focus();
        *focus_requested = false;
    }
    let tokens: Vec<String> = query
        .split_whitespace()
        .map(str::to_ascii_lowercase)
        .collect();
    let matches: Vec<&SearchResult> = entries
        .iter()
        .filter(|r| {
            let lower = r.path.to_ascii_lowercase();
            tokens.iter().all(|tok| lower.contains(tok))
        })
        .take(200)
        .collect();

    update_list_selection(ui, selected_idx, matches.len());

    if ui.input(|i| i.key_pressed(Key::Enter))
        && let Some(hit) = matches.get(*selected_idx)
    {
        mc.app
            .reveal_in_pane(mc.pane_id, PathBuf::from(&hit.path), mc.ctx);
        *mc.close_win = true;
    }

    if loading {
        ui.label(RichText::new("Scanning files…").color(t.text_dim));
    } else if let Some(err) = error {
        ui.label(RichText::new(err).color(t.red));
    } else {
        ui.label(
            RichText::new(format!("{} / {} file(s)", matches.len(), entries.len())).color(t.text_dim),
        );
        let mut jump = None;
        ScrollArea::vertical().max_height(320.0).show(ui, |ui| {
            for (idx, hit) in matches.iter().enumerate() {
                let is_sel = idx == *selected_idx;
                let lbl = if hit.dir {
                    format!("[dir] {}", hit.path)
                } else {
                    hit.path.clone()
                };
                if ui
                    .selectable_label(
                        is_sel,
                        RichText::new(lbl)
                            .monospace()
                            .size(12.0)
                            .color(if hit.dir { t.cyan } else { t.blue }),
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
    let t = mc.theme;
    ui.horizontal(|ui| {
        let resp = ui.add(
            egui::TextEdit::singleline(query)
                .desired_width(340.0)
                .hint_text("Search query…")
                .font(FontId::monospace(12.5)),
        );
        if *focus_requested {
            resp.request_focus();
            *focus_requested = false;
        }
        egui::ComboBox::from_id_salt("search_mode_combo")
            .selected_text(match mode {
                SearchMode::Name => "Filename (fd)",
                SearchMode::Content => "Content (rg)",
            })
            .show_ui(ui, |ui| {
                ui.selectable_value(mode, SearchMode::Name, "Filename (fd)");
                ui.selectable_value(mode, SearchMode::Content, "Content (rg)");
            });
        let enter = resp.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
        if (ui.button("Find").clicked() || enter)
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
            let show_hidden = snap.pref.show_hidden;
            let cur_seq = *seq;
            let tx = mc.app.tx.clone();
            let ctx_clone = mc.ctx.clone();
            mc.app.runtime.spawn(async move {
                let res = search_files(&dir, &q, m, show_hidden)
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
        ui.label(RichText::new("Searching…").color(t.text_dim));
    } else if let Some(err) = error {
        ui.label(RichText::new(err.as_str()).color(t.red));
    } else {
        ui.label(RichText::new(format!("{} result(s)", results.len())).color(t.text_dim));
    }

    let mut jump_path: Option<String> = None;
    ScrollArea::vertical().max_height(320.0).show(ui, |ui| {
        for hit in results.iter() {
            let prefix = if hit.dir { "[dir] " } else { "" };
            let label = match hit.line {
                Some(ln) => format!("{prefix}{}:{} ({})", hit.name, ln, hit.path),
                None => format!("{prefix}{}", hit.path),
            };
            if ui
                .selectable_label(
                    false,
                    RichText::new(label)
                        .monospace()
                        .size(12.0)
                        .color(if hit.dir { t.cyan } else { t.blue }),
                )
                .clicked()
            {
                jump_path = Some(hit.path.clone());
            }
            if let Some(snip) = &hit.snippet {
                ui.label(
                    RichText::new(snip)
                        .monospace()
                        .size(11.0)
                        .color(t.text_dim),
                );
            }
        }
    });
    if let Some(path) = jump_path {
        mc.app
            .reveal_in_pane(mc.pane_id, PathBuf::from(path), mc.ctx);
        *mc.close_win = true;
    }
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
