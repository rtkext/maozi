use super::GlazaApp;
use crate::state::{AppEvent, PreviewState};
use eframe::egui;
use glaza_preview::{
    PreviewData, PreviewLimits, guess_mime_for_path, read_metadata, read_preview_with_limits,
};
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
        let (entry, show_hidden) = {
            let pane = self.workspace.active_pane();
            let Some(entry) = pane.hovered_entry().cloned() else {
                self.preview.debounce = None;
                self.preview.state = PreviewState::Idle;
                return;
            };
            let show_hidden = pane.snapshot.as_ref().is_some_and(|s| s.pref.show_hidden);
            (entry, show_hidden)
        };

        let is_warm = self.preview.cache.iter().any(|c| {
            c.path == entry.path && c.mtime == entry.mtime && c.show_hidden == show_hidden
        });
        if delay_ms == 0 || is_warm {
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

    /// Resolve a preview from cache or spawn an async load task for `entry` using lightweight
    /// `PreviewLimits::for_preview()` (same loader pipeline as Quick Look, at lower resolution).
    pub(crate) fn start_preview_load(&mut self, entry: &Entry, ctx: &egui::Context) {
        let path = entry.path.clone();
        let entry_size = entry.size;
        let mtime = entry.mtime;
        let perm_hint = entry.perm.clone();
        let show_hidden = self
            .workspace
            .active_pane()
            .snapshot
            .as_ref()
            .is_some_and(|s| s.pref.show_hidden);

        // Avoid restarting in-flight or already-displayed work when Yazi snapshots arrive late.
        match &self.preview.state {
            PreviewState::Loading {
                path: cur_path,
                mtime: cur_mtime,
                show_hidden: cur_hidden,
                ..
            } if *cur_path == path && *cur_mtime == mtime && *cur_hidden == show_hidden => {
                return;
            }
            PreviewState::Loaded {
                path: cur_path,
                mtime: cur_mtime,
                show_hidden: cur_hidden,
                metadata,
                ..
            } if *cur_path == path && *cur_mtime == mtime && *cur_hidden == show_hidden => {
                if metadata.is_none() && self.preview.show_metadata {
                    self.spawn_preview_metadata(
                        self.preview.seq,
                        &path,
                        mtime,
                        show_hidden,
                        perm_hint,
                        ctx,
                    );
                }
                return;
            }
            _ => {}
        }

        if let Some(cached) = self.preview.take_cached(&path, mtime, show_hidden) {
            let need_meta = cached.metadata.is_none() && self.preview.show_metadata;
            let rendered_lines = cached.lines_cache.len().min(450);
            self.preview.state = PreviewState::Loaded {
                path: path.clone(),
                mtime,
                show_hidden,
                data: cached.data,
                texture: cached.texture,
                rendered_lines,
                lines_cache: cached.lines_cache,
                metadata: cached.metadata,
            };
            if need_meta {
                self.spawn_preview_metadata(
                    self.preview.seq,
                    &path,
                    mtime,
                    show_hidden,
                    perm_hint,
                    ctx,
                );
            }
            return;
        }

        self.preview.seq += 1;
        let seq = self.preview.seq;
        self.preview.latest_seq.store(seq, Ordering::Relaxed);
        self.preview.state = PreviewState::Loading {
            path: path.clone(),
            mtime,
            show_hidden,
            metadata: None,
        };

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

        let tx = self.tx.clone();
        let ctx_clone = ctx.clone();
        let latest = self.preview.latest_seq.clone();
        let path_for_preview = path.clone();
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
                        path: &path_for_preview,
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
                read_preview_with_limits(
                    &path_for_preview,
                    show_hidden,
                    seq,
                    Some(latest),
                    PreviewLimits::for_preview(),
                )
                .await
                .map_err(|e| format!("{e:#}"))
            };
            let _ = tx.send(AppEvent::PreviewLoaded {
                seq,
                path: path_for_preview,
                mtime,
                show_hidden,
                result: Box::new(result),
            });
            ctx_clone.request_repaint();
        });

        // Compute heavy metadata (SHA-256, EXIF, ffprobe, hdiutil) out-of-band so preview renders immediately.
        if self.preview.show_metadata {
            self.spawn_preview_metadata(seq, &path, mtime, show_hidden, perm_hint, ctx);
        }
    }

    /// Triggers background metadata computation for `entry` when the metadata section is expanded.
    pub(crate) fn ensure_preview_metadata(&mut self, entry: &Entry, ctx: &egui::Context) {
        if !self.preview.show_metadata {
            return;
        }
        let show_hidden = self
            .workspace
            .active_pane()
            .snapshot
            .as_ref()
            .is_some_and(|s| s.pref.show_hidden);
        let needs_meta = match &self.preview.state {
            PreviewState::Loaded {
                path,
                mtime,
                show_hidden: sh,
                metadata,
                ..
            } => path == &entry.path && *mtime == entry.mtime && *sh == show_hidden && metadata.is_none(),
            _ => false,
        };
        if needs_meta {
            self.spawn_preview_metadata(
                self.preview.seq,
                &entry.path,
                entry.mtime,
                show_hidden,
                entry.perm.clone(),
                ctx,
            );
        }
    }

    fn spawn_preview_metadata(
        &self,
        seq: u64,
        path: &str,
        mtime: Option<f64>,
        show_hidden: bool,
        perm_hint: Option<String>,
        ctx: &egui::Context,
    ) {
        let tx = self.tx.clone();
        let ctx_clone = ctx.clone();
        let latest = self.preview.latest_seq.clone();
        let path = path.to_owned();
        self.runtime.spawn(async move {
            if latest.load(Ordering::Relaxed) != seq {
                return;
            }
            let path_bg = path.clone();
            let meta_res = tokio::task::spawn_blocking(move || {
                read_metadata(&path_bg, perm_hint.as_deref()).ok()
            })
            .await
            .ok()
            .flatten();
            if latest.load(Ordering::Relaxed) != seq {
                return;
            }
            if let Some(metadata) = meta_res {
                let _ = tx.send(AppEvent::PreviewMetadataLoaded {
                    path,
                    mtime,
                    show_hidden,
                    metadata,
                });
                ctx_clone.request_repaint();
            }
        });
    }
}
