use super::GlazaApp;
use crate::state::{AppEvent, PreviewState};
use eframe::egui;
use glaza_preview::{PreviewData, guess_mime_for_path, read_metadata, read_preview};
use glaza_yazi::{Entry, PluginBridgeRequest};
use std::{
    path::Path,
    sync::atomic::Ordering,
    time::{Duration, Instant},
};

impl GlazaApp {
    /// Schedule or immediately trigger loading the preview for the active pane's hovered entry.
    pub(crate) fn schedule_shared_preview(&mut self, delay_ms: u64, ctx: &egui::Context) {
        if !self.preview.show_preview {
            self.preview.debounce = None;
            return;
        }
        let pane = self.workspace.active_pane();
        let Some(entry) = pane.hovered_entry().cloned() else {
            self.preview.debounce = None;
            self.preview.state = PreviewState::Idle;
            return;
        };

        if delay_ms == 0 {
            self.preview.debounce = None;
            self.start_preview_load(&entry, ctx);
        } else {
            self.preview.debounce = Some((
                Instant::now() + Duration::from_millis(delay_ms.min(25)),
                self.workspace.active_pane,
                entry,
            ));
            ctx.request_repaint_after(Duration::from_millis(delay_ms.min(25) + 5));
        }
    }

    /// Resolve a preview from cache or spawn an async load task for `entry`.
    pub(crate) fn start_preview_load(&mut self, entry: &Entry, ctx: &egui::Context) {
        self.preview.seq += 1;
        let seq = self.preview.seq;
        self.preview.latest_seq.store(seq, Ordering::Relaxed);

        let path = entry.path.clone();
        let entry_size = entry.size;
        let mtime = entry.mtime;
        let perm_hint = entry.perm.clone();
        let mime = guess_mime_for_path(Path::new(&path), entry.dir);
        let plugin_run = self
            .yazi_config
            .matching_previewer_for(Path::new(&path), entry.dir, mime)
            .map(|r| r.run.clone());
        let client_opt = if plugin_run.is_some() {
            self.client.clone()
        } else {
            None
        };
        let show_hidden = self
            .workspace
            .active_pane()
            .snapshot
            .as_ref()
            .is_some_and(|s| s.pref.show_hidden);

        if let Some(cached) = self.preview.take_cached(&path, mtime, show_hidden) {
            let rendered_lines = cached.lines_cache.len().min(450);
            self.preview.state = PreviewState::Loaded {
                data: cached.data,
                texture: cached.texture,
                rendered_lines,
                lines_cache: cached.lines_cache,
                metadata: cached.metadata,
            };
            return;
        }

        self.preview.state = PreviewState::Loading(None);

        let tx = self.tx.clone();
        let ctx_clone = ctx.clone();
        let latest = self.preview.latest_seq.clone();
        self.runtime.spawn(async move {
            let mut plugin_out: Option<PreviewData> = None;
            if let (Some(client), Some(rule_run)) = (client_opt, plugin_run)
                && latest.load(Ordering::Relaxed) == seq
            {
                let plugin_name = rule_run
                    .split_whitespace()
                    .next()
                    .unwrap_or(&rule_run)
                    .to_owned();
                if let Ok(out) = client
                    .run_plugin_bridge(PluginBridgeRequest {
                        mode: "peek",
                        plugin_run: &rule_run,
                        path: &path,
                        mime,
                        cols: 80,
                        rows: 40,
                        skip: 0,
                    })
                    .await
                    && !out.fallback_code
                    && out.error.is_none()
                    && !out.lines.is_empty()
                {
                    plugin_out = Some(PreviewData::Plugin {
                        plugin: plugin_name,
                        lines: out.lines,
                        total_bytes: entry_size,
                    });
                }
            }

            let result = if let Some(p_data) = plugin_out {
                Ok(p_data)
            } else {
                read_preview(&path, show_hidden, seq, Some(&latest))
                    .await
                    .map_err(|e| format!("{e:#}"))
            };
            let metadata = if matches!(&result, Ok(PreviewData::Cancelled)) {
                None
            } else {
                read_metadata(&path, perm_hint.as_deref()).ok()
            };
            let _ = tx.send(AppEvent::PreviewLoaded {
                seq,
                path,
                mtime,
                show_hidden,
                result: Box::new(result),
                metadata,
            });
            ctx_clone.request_repaint();
        });
    }
}
