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
                } => {
                    if seq != self.preview.seq {
                        continue;
                    }
                    match *result {
                        Ok(mut data) => {
                            if matches!(data, PreviewData::Cancelled) {
                                continue;
                            }
                            let existing_meta = match &self.preview.state {
                                PreviewState::Loading {
                                    path: cur_path,
                                    mtime: cur_mtime,
                                    show_hidden: cur_hidden,
                                    metadata,
                                } if *cur_path == path
                                    && *cur_mtime == mtime
                                    && *cur_hidden == show_hidden =>
                                {
                                    metadata.clone()
                                }
                                _ => None,
                            };
                            let texture_id = format!("preview:{path}:{seq}");
                            let (texture, approx_bytes) =
                                upload_image_texture(ctx, &mut data, &texture_id);
                            let lines_cache = Arc::new(match &data {
                                PreviewData::Text { content, .. }
                                | PreviewData::Document { content, .. } => {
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
                                path: path.clone(),
                                mtime,
                                show_hidden,
                                data: Arc::clone(&data),
                                texture: texture.clone(),
                                lines_cache: Arc::clone(&lines_cache),
                                metadata: existing_meta.clone(),
                                approx_bytes,
                            });
                            self.preview.state = PreviewState::Loaded {
                                path,
                                mtime,
                                show_hidden,
                                data,
                                texture,
                                rendered_lines,
                                lines_cache,
                                metadata: existing_meta,
                            };
                        }
                        Err(err) => {
                            self.preview.state = PreviewState::Error(err);
                        }
                    }
                }
                AppEvent::PreviewMetadataLoaded {
                    path,
                    mtime,
                    show_hidden,
                    metadata,
                } => {
                    if let Some(cached) = self.preview.cache.iter_mut().find(|c| {
                        c.path == path && c.mtime == mtime && c.show_hidden == show_hidden
                    }) {
                        cached.metadata = Some(metadata.clone());
                    }
                    match &mut self.preview.state {
                        PreviewState::Loading {
                            path: cur_path,
                            mtime: cur_mtime,
                            show_hidden: cur_hidden,
                            metadata: slot,
                        }
                        | PreviewState::Loaded {
                            path: cur_path,
                            mtime: cur_mtime,
                            show_hidden: cur_hidden,
                            metadata: slot,
                            ..
                        } if *cur_path == path
                            && *cur_mtime == mtime
                            && *cur_hidden == show_hidden =>
                        {
                            *slot = Some(metadata);
                        }
                        _ => {}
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
                        apply_list_modal_result(entries, loading, error, result);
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
                        apply_list_modal_result(entries, loading, error, result);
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
                    seq,
                    path,
                    fallback_bytes,
                    result,
                } => {
                    if let Some(ModalState::QuickLook(ql)) = &mut self.modal
                        && ql.seq == seq
                        && ql.path == path
                    {
                        match *result {
                            Ok(mut data) => {
                                if matches!(data, PreviewData::Cancelled) {
                                    continue;
                                }
                                let texture_id = format!("ql:{path}:{seq}");
                                let (texture, _) =
                                    upload_image_texture(ctx, &mut data, &texture_id);
                                if ql.loading {
                                    ql.apply_preview(Arc::new(data), texture, fallback_bytes);
                                } else {
                                    ql.apply_preview_preserving_zoom(
                                        Arc::new(data),
                                        texture,
                                        fallback_bytes,
                                    );
                                }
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
                AppEvent::QuickLookPdfPageLoaded {
                    seq,
                    path,
                    page,
                    result,
                } => {
                    if let Some(ModalState::QuickLook(ql)) = &mut self.modal
                        && ql.seq == seq
                        && ql.path == path
                    {
                        ql.pdf_pending.remove(&page);
                        if let Ok(mut data) = *result
                            && !matches!(data, PreviewData::Cancelled)
                        {
                            let texture_id = format!("ql_pdf:{path}:{page}:{seq}");
                            if let (Some(tex), _) =
                                upload_image_texture(ctx, &mut data, &texture_id)
                            {
                                ql.insert_pdf_page_texture(page, tex);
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
                pane.history_back.push_back(prev);
                if pane.history_back.len() > 80 {
                    pane.history_back.pop_front();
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

fn upload_image_texture(
    ctx: &egui::Context,
    data: &mut PreviewData,
    texture_id: &str,
) -> (Option<egui::TextureHandle>, usize) {
    if let Some((tex_width, tex_height, rgba)) = data.take_raster_rgba() {
        let img = ColorImage::from_rgba_unmultiplied([tex_width, tex_height], &rgba);
        let approx_bytes = tex_width * tex_height * 4;
        return (
            Some(ctx.load_texture(texture_id, img, TextureOptions::LINEAR)),
            approx_bytes,
        );
    }
    match data {
        PreviewData::Text { content, .. } | PreviewData::Document { content, .. } => {
            (None, content.len())
        }
        PreviewData::Plugin { lines, .. } => (None, lines.iter().map(|l| l.len() + 1).sum()),
        PreviewData::Binary { bytes, .. } => (None, bytes.len() + 512),
        _ => (None, 4096),
    }
}

fn apply_list_modal_result<T>(
    entries: &mut Vec<T>,
    loading: &mut bool,
    error: &mut Option<String>,
    result: Result<Vec<T>, String>,
) {
    *loading = false;
    match result {
        Ok(list) => {
            *entries = list;
            *error = None;
        }
        Err(err) => *error = Some(err),
    }
}
