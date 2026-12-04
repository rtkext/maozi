use super::GlazaApp;
use crate::state::{AppEvent, CachedPreview, HistoryOp, ModalState, PreviewState};
use eframe::egui::{self, ColorImage, TextureOptions};
use glaza_preview::PreviewData;
use glaza_yazi::{Action, Snapshot};
use std::{sync::Arc, time::Instant};

impl GlazaApp {
    /// Drain queued background events, update debounced previews, and expire toasts.
    pub(crate) fn poll_events(&mut self, ctx: &egui::Context) {
        while let Ok(ev) = self.rx.try_recv() {
            match ev {
                AppEvent::SessionStarted { result } => match result {
                    Ok(session) => {
                        let client = session.client();
                        self.client = Some(client);
                        self.session = Some(session);
                        self.browse_pane(0, None, HistoryOp::None, ctx);
                    }
                    Err(err) => self.show_toast(err, true),
                },
                AppEvent::Snapshot {
                    pane_id,
                    nav_seq,
                    yank_seq,
                    history,
                    result,
                } => match *result {
                    Ok(snap) => {
                        self.apply_snapshot(pane_id, nav_seq, yank_seq, history, snap, ctx);
                    }
                    Err(err) => self.show_toast(err, true),
                },
                AppEvent::PreviewLoaded {
                    seq,
                    path,
                    mtime,
                    show_hidden,
                    result,
                    metadata,
                } => {
                    if seq != self.preview.seq {
                        continue;
                    }
                    match *result {
                        Ok(mut data) => {
                            if matches!(data, PreviewData::Cancelled) {
                                continue;
                            }
                            let mut approx_bytes = 4096usize;
                            let texture = match &mut data {
                                PreviewData::Image {
                                    tex_width,
                                    tex_height,
                                    rgba,
                                    ..
                                } => {
                                    let img = ColorImage::from_rgba_unmultiplied(
                                        [*tex_width, *tex_height],
                                        rgba,
                                    );
                                    approx_bytes = (*tex_width) * (*tex_height) * 4;
                                    // Free CPU pixel buffer once uploaded to GPU texture.
                                    *rgba = Vec::new();
                                    rgba.shrink_to_fit();
                                    Some(ctx.load_texture(
                                        format!("preview:{path}:{seq}"),
                                        img,
                                        TextureOptions::LINEAR,
                                    ))
                                }
                                PreviewData::Text { content, .. } => {
                                    approx_bytes = content.len();
                                    None
                                }
                                PreviewData::Plugin { lines, .. } => {
                                    approx_bytes = lines.iter().map(|l| l.len() + 1).sum();
                                    None
                                }
                                _ => None,
                            };
                            let lines_cache = Arc::new(match &data {
                                PreviewData::Text { content, .. } => {
                                    let mut lines: Vec<String> =
                                        content.split('\n').map(str::to_owned).collect();
                                    if lines.len() > 1 && lines.last().is_some_and(String::is_empty) {
                                        lines.pop();
                                    }
                                    lines
                                }
                                PreviewData::Plugin { lines, .. } => lines.clone(),
                                _ => Vec::new(),
                            });
                            let data = Arc::new(data);
                            let rendered_lines = lines_cache.len().min(450);
                            self.preview.insert_cache(CachedPreview {
                                path,
                                mtime,
                                show_hidden,
                                data: Arc::clone(&data),
                                texture: texture.clone(),
                                lines_cache: Arc::clone(&lines_cache),
                                metadata: metadata.clone(),
                                approx_bytes,
                            });
                            self.preview.state = PreviewState::Loaded {
                                data,
                                texture,
                                rendered_lines,
                                lines_cache,
                                metadata,
                            };
                        }
                        Err(err) => {
                            self.preview.state = PreviewState::Error(err);
                        }
                    }
                }
                AppEvent::SearchResults { seq, result } => {
                    if let Some(ModalState::Search {
                        searching,
                        results,
                        error,
                        seq: cur_seq,
                        ..
                    }) = &mut self.modal
                        && *cur_seq == seq
                    {
                        *searching = false;
                        match result {
                            Ok(hits) => {
                                *results = hits;
                                *error = None;
                            }
                            Err(err) => *error = Some(err),
                        }
                    }
                }
                AppEvent::ShellFinished {
                    task_id,
                    interactive,
                    result,
                } => {
                    match &result {
                        Ok((code, out)) => {
                            let summary = if out.trim().is_empty() {
                                format!("Exit code {code}")
                            } else {
                                format!("Exit code {code}: {}", out.lines().next().unwrap_or(""))
                            };
                            self.tasks.finish(task_id, *code == 0, Some(summary));
                            if !interactive {
                                self.show_toast(
                                    format!(
                                        "Shell exited {code}{}",
                                        if out.trim().is_empty() { "" } else { " (see w Tasks)" }
                                    ),
                                    *code != 0,
                                );
                            }
                        }
                        Err(err) => {
                            self.tasks.finish(task_id, false, Some(err.clone()));
                            if !interactive {
                                self.show_toast(err.clone(), true);
                            }
                        }
                    }
                    if let Some(ModalState::Shell {
                        running,
                        exit_code,
                        output,
                        ..
                    }) = &mut self.modal
                    {
                        *running = false;
                        match result {
                            Ok((code, out)) => {
                                *exit_code = Some(code);
                                *output = Some(out);
                            }
                            Err(err) => {
                                *exit_code = Some(-1);
                                *output = Some(err);
                            }
                        }
                    }
                    let pane_id = self.workspace.active_pane;
                    self.dispatch_pane(pane_id, Action::Refresh, HistoryOp::None, ctx);
                }
                AppEvent::ZoxideLoaded { result } => {
                    if let Some(ModalState::Zoxide {
                        entries,
                        loading,
                        error,
                        ..
                    }) = &mut self.modal
                    {
                        *loading = false;
                        match result {
                            Ok(list) => {
                                *entries = list;
                                *error = None;
                            }
                            Err(err) => *error = Some(err),
                        }
                    }
                }
                AppEvent::FzfLoaded { result } => {
                    if let Some(ModalState::Fzf {
                        entries,
                        loading,
                        error,
                        ..
                    }) = &mut self.modal
                    {
                        *loading = false;
                        match result {
                            Ok(list) => {
                                *entries = list;
                                *error = None;
                            }
                            Err(err) => *error = Some(err),
                        }
                    }
                }
                AppEvent::SpotPluginLoaded {
                    path,
                    plugin,
                    result,
                } => {
                    if let Some(ModalState::Spot(spot)) = &mut self.modal
                        && spot.entry.path == path
                    {
                        spot.spot_loading = false;
                        match result {
                            Ok(out) => {
                                spot.plugin_name = Some(plugin);
                                spot.plugin_rows = out.rows;
                                spot.plugin_lines = out.lines;
                            }
                            Err(err) => {
                                spot.plugin_name = Some(plugin);
                                spot.plugin_lines = vec![format!("Spotter error: {err}")];
                            }
                        }
                    }
                }
                AppEvent::QuickLookLoaded {
                    path,
                    fallback_bytes,
                    result,
                } => {
                    if let Some(ModalState::QuickLook(ql)) = &mut self.modal
                        && ql.path == path
                    {
                        match *result {
                            Ok(mut data) => {
                                let texture = match &mut data {
                                    PreviewData::Image {
                                        tex_width,
                                        tex_height,
                                        rgba,
                                        ..
                                    } if !rgba.is_empty() => {
                                        let img = ColorImage::from_rgba_unmultiplied(
                                            [*tex_width, *tex_height],
                                            rgba,
                                        );
                                        *rgba = Vec::new();
                                        rgba.shrink_to_fit();
                                        Some(ctx.load_texture(
                                            format!("ql:{path}"),
                                            img,
                                            TextureOptions::LINEAR,
                                        ))
                                    }
                                    _ => None,
                                };
                                ql.apply_preview(Arc::new(data), texture, fallback_bytes);
                            }
                            Err(err) => {
                                ql.apply_preview(
                                    Arc::new(PreviewData::Empty {
                                        message: format!("Quick Look error: {err}"),
                                    }),
                                    None,
                                    fallback_bytes,
                                );
                            }
                        }
                    }
                }
                AppEvent::Toast { text, is_error } => {
                    self.show_toast(text, is_error);
                }
            }
        }

        if let Some((due, pane_id, entry)) = self.preview.debounce.clone()
            && Instant::now() >= due
        {
            self.preview.debounce = None;
            if pane_id == self.workspace.active_pane {
                self.start_preview_load(&entry, ctx);
            }
        }

        if let Some(toast) = &self.toast
            && Instant::now() >= toast.expires
        {
            self.toast = None;
        }
    }

    /// Apply a received Yazi snapshot to `pane_id`, preserving history and optimistic cursor state.
    pub(crate) fn apply_snapshot(
        &mut self,
        pane_id: usize,
        nav_seq: u64,
        yank_seq: u64,
        history: HistoryOp,
        mut snap: Snapshot,
        ctx: &egui::Context,
    ) {
        let active_pane = self.workspace.active_pane;
        let pane = &mut self.workspace.panes[pane_id];
        let prev_cwd = pane.snapshot.as_ref().map(|s| s.cwd.clone());
        let cwd_changed = prev_cwd.as_deref() != Some(snap.cwd.as_str());

        if let Some(prev) = prev_cwd
            && prev != snap.cwd
        {
            if history == HistoryOp::Push {
                pane.history_back.push(prev);
                if pane.history_back.len() > 80 {
                    pane.history_back.remove(0);
                }
                pane.history_forward.clear();
            }
            pane.anchor_index = None;
            pane.visual_anchor = None;
            pane.filter.clear();
        }

        if pane.pending_cwd.as_deref() == Some(snap.cwd.as_str()) || cwd_changed {
            pane.pending_cwd = None;
        }
        if !cwd_changed && nav_seq != 0 && nav_seq != pane.nav_seq {
            // Preserve newer optimistic cursor while Yazi catches up.
            if let Some(cur) = &pane.snapshot {
                snap.cursor = cur.cursor;
                snap.hovered = cur.hovered.clone();
            }
        }
        if yank_seq != 0
            && yank_seq < pane.yank_seq
            && let Some(cur) = &pane.snapshot
        {
            // Preserve newer optimistic cut/yank buffer while earlier tasks drain.
            snap.yanked = cur.yanked.clone();
        }

        if pane_id == active_pane
            && let Some(active_tab) = snap.tabs.iter().find(|t| t.active)
        {
            pane.tab_index = active_tab.index;
        }

        let notice = snap.notice.clone();
        let plugin_notices = snap.plugin_notices.clone();
        let init_error = snap.init_error.clone();
        pane.snapshot = Some(Arc::new(snap));
        pane.scroll_to_cursor = true;

        if let Some(err) = init_error
            && self.plugin_init_error.as_deref() != Some(err.as_str())
        {
            self.plugin_init_error = Some(err.clone());
            self.show_toast(format!("Yazi init.lua error: {err}"), true);
        }

        if let Some(msg) = notice {
            self.show_toast(msg, false);
        }
        for pn in plugin_notices {
            let text = if pn.title.is_empty() || pn.content.is_empty() {
                format!("{}{}", pn.title, pn.content)
            } else {
                format!("{}: {}", pn.title, pn.content)
            };
            if !text.trim().is_empty() {
                self.show_toast(text, pn.level == "error");
            }
        }

        if pane_id == active_pane {
            self.schedule_shared_preview(0, ctx);
        }
    }
}
