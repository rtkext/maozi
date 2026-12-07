use super::GlazaApp;
use crate::state::{
    AppEvent, HistoryOp, ModalState, PreviewState, QuickLookState, SplitMode, TaskStatus,
};
use eframe::egui;
use glaza_platform::{
    is_archive_path, list_applications_for_path, open_with_default, run_shell_command,
    toggle_quick_look,
};
use glaza_preview::{
    PreviewData, PreviewLimits, read_pdf_page_from_source, read_preview_with_limits,
};
use glaza_yazi::{Action, Client, Entry, Snapshot, find_paste_conflicts};
use glaza_yazi_config::expand_yazi_command;
use std::{
    fs,
    future::Future,
    path::{Path, PathBuf},
    sync::atomic::Ordering,
    time::{Duration, Instant},
};

impl GlazaApp {
    /// Run a serialized Yazi future on the Tokio runtime and send its resulting snapshot back.
    pub(crate) fn spawn_yazi<F>(
        &self,
        pane_id: usize,
        nav_seq: u64,
        history: HistoryOp,
        ctx: &egui::Context,
        task: F,
    ) where
        F: Future<Output = anyhow::Result<Snapshot>> + Send + 'static,
    {
        let tx = self.tx.clone();
        let ctx_clone = ctx.clone();
        let lock = self.op_lock.clone();
        let yank_seq = self.workspace.panes[pane_id].yank_seq;
        self.runtime.spawn(async move {
            let _guard = lock.lock().await;
            let result = task.await.map_err(|e| format!("{e:#}"));
            let _ = tx.send(AppEvent::Snapshot {
                pane_id,
                nav_seq,
                yank_seq,
                history,
                result: Box::new(result),
            });
            ctx_clone.request_repaint();
        });
    }

    /// Return the active Yazi client and an optional tab index to switch to before operating on `pane_id`.
    pub(crate) fn ensure_tab_prefix(&self, pane_id: usize) -> Option<(Client, Option<usize>)> {
        let client = self.client.clone()?;
        let target_tab = self.workspace.panes[pane_id].tab_index;
        let current_yazi_tab = self
            .workspace
            .active_pane()
            .snapshot
            .as_ref()
            .and_then(|s| s.tabs.iter().find(|t| t.active).map(|t| t.index));
        // Only issue tab_switch once the initial Yazi snapshot has established tab state.
        let switch_to = current_yazi_tab
            .filter(|&cur| cur != target_tab)
            .map(|_| target_tab);
        Some((client, switch_to))
    }

    /// Browse a directory (or the current directory if `path` is `None`) in `pane_id`.
    pub(crate) fn browse_pane(
        &mut self,
        pane_id: usize,
        path: Option<String>,
        history: HistoryOp,
        ctx: &egui::Context,
    ) {
        let Some((client, switch_to)) = self.ensure_tab_prefix(pane_id) else {
            return;
        };
        let nav_seq = self.workspace.panes[pane_id].bump_nav_seq();
        if let Some(target) = &path {
            self.workspace.panes[pane_id].pending_cwd = Some(target.clone());
        }
        self.spawn_yazi(pane_id, nav_seq, history, ctx, async move {
            if let Some(tab) = switch_to {
                client.dispatch(Action::TabSwitch { index: tab }).await?;
            }
            client.browse(path.as_deref()).await
        });
    }

    /// Dispatch a single Yazi `Action` scoped to `pane_id`.
    pub(crate) fn dispatch_pane(
        &self,
        pane_id: usize,
        action: Action,
        history: HistoryOp,
        ctx: &egui::Context,
    ) {
        let Some((client, switch_to)) = self.ensure_tab_prefix(pane_id) else {
            return;
        };
        let nav_seq = self.workspace.panes[pane_id].nav_seq;
        self.spawn_yazi(pane_id, nav_seq, history, ctx, async move {
            if let Some(tab) = switch_to {
                client.dispatch(Action::TabSwitch { index: tab }).await?;
            }
            client.dispatch(action).await
        });
    }

    /// Reveal `path` in `pane_id` and push the previous directory onto history.
    pub(crate) fn reveal_in_pane(&self, pane_id: usize, path: PathBuf, ctx: &egui::Context) {
        let Some((client, switch_to)) = self.ensure_tab_prefix(pane_id) else {
            return;
        };
        let nav_seq = self.workspace.panes[pane_id].nav_seq;
        self.spawn_yazi(pane_id, nav_seq, HistoryOp::Push, ctx, async move {
            if let Some(tab) = switch_to {
                client.dispatch(Action::TabSwitch { index: tab }).await?;
            }
            client.reveal(&path).await
        });
    }

    /// Optimistically move the cursor in `pane_id` to `orig_index` and sync with Yazi.
    pub(crate) fn move_cursor_to(
        &mut self,
        pane_id: usize,
        orig_index: usize,
        ctx: &egui::Context,
    ) {
        let (visual_paths, nav_seq, latest_nav) = {
            let pane = &mut self.workspace.panes[pane_id];
            if pane
                .snapshot
                .as_ref()
                .is_none_or(|s| s.files.is_empty())
            {
                return;
            }
            let nav_seq = pane.bump_nav_seq();
            let latest_nav = pane.latest_nav_seq.clone();
            let visual_anchor = pane.visual_anchor;
            pane.scroll_to_cursor = true;

            let snap = std::sync::Arc::make_mut(pane.snapshot.as_mut().unwrap());
            let clamped = orig_index.min(snap.files.len() - 1);
            snap.cursor = clamped;
            snap.hovered = Some(snap.files[clamped].path.clone());

            let vp = if let Some(anchor) = visual_anchor {
                let lo = anchor.min(clamped);
                let hi = anchor.max(clamped).min(snap.files.len() - 1);
                let paths: Vec<String> = snap.files[lo..=hi]
                    .iter()
                    .map(|e| e.path.clone())
                    .collect();
                snap.selected = paths.clone();
                Some((clamped, paths))
            } else {
                None
            };
            (vp, nav_seq, latest_nav)
        };

        if pane_id == self.workspace.active_pane {
            self.schedule_shared_preview(55, ctx);
        }
        if let Some((clamped, paths)) = visual_paths {
            let Some((client, switch_to)) = self.ensure_tab_prefix(pane_id) else {
                return;
            };
            let tx = self.tx.clone();
            let ctx_clone = ctx.clone();
            let lock = self.op_lock.clone();
            let yank_seq = self.workspace.panes[pane_id].yank_seq;
            self.runtime.spawn(async move {
                let _guard = lock.lock().await;
                if latest_nav.load(Ordering::Relaxed) != nav_seq {
                    return;
                }
                let result: anyhow::Result<Snapshot> = async {
                    if let Some(tab) = switch_to {
                        client.dispatch(Action::TabSwitch { index: tab }).await?;
                    }
                    client.dispatch(Action::SelectPaths { paths }).await?;
                    client.dispatch(Action::HoverIndex { index: clamped }).await
                }
                .await;
                let _ = tx.send(AppEvent::Snapshot {
                    pane_id,
                    nav_seq,
                    yank_seq,
                    history: HistoryOp::None,
                    result: Box::new(result.map_err(|e| format!("{e:#}"))),
                });
                ctx_clone.request_repaint();
            });
        } else {
            self.dispatch_pane(
                pane_id,
                Action::HoverIndex { index: orig_index },
                HistoryOp::None,
                ctx,
            );
        }
    }

    /// Move the active pane's cursor by `delta` among visible (filtered) entries.
    pub(crate) fn move_visible_by(&mut self, delta: isize, ctx: &egui::Context) {
        let pane_id = self.workspace.active_pane;
        let visible_indices: Vec<usize> = self.workspace.panes[pane_id]
            .visible_entries()
            .into_iter()
            .map(|(idx, _)| idx)
            .collect();
        if visible_indices.is_empty() {
            return;
        }
        let cursor = self.workspace.panes[pane_id]
            .snapshot
            .as_ref()
            .map_or(0, |s| s.cursor);
        let cur_pos = visible_indices.iter().position(|&idx| idx == cursor);
        let target_pos = match cur_pos {
            Some(pos) => (pos as isize + delta).clamp(0, visible_indices.len() as isize - 1) as usize,
            None => {
                if delta >= 0 {
                    0
                } else {
                    visible_indices.len() - 1
                }
            }
        };
        self.move_cursor_to(pane_id, visible_indices[target_pos], ctx);
    }

    /// Focus `target_idx` in split mode and synchronize preview and Yazi's active tab.
    pub(crate) fn focus_pane(&mut self, target_idx: usize, ctx: &egui::Context) {
        if self.workspace.active_pane == target_idx {
            return;
        }
        self.workspace.active_pane = target_idx;
        self.schedule_shared_preview(0, ctx);
        let tab_idx = self.workspace.panes[target_idx].tab_index;
        self.dispatch_pane(
            target_idx,
            Action::TabSwitch { index: tab_idx },
            HistoryOp::None,
            ctx,
        );
    }

    /// Toggle between single-pane and dual-pane split view.
    pub(crate) fn toggle_split(&mut self, ctx: &egui::Context) {
        if self.workspace.split_mode == SplitMode::Single {
            let tabs_len = self.workspace.panes[0]
                .snapshot
                .as_ref()
                .map_or(0, |s| s.tabs.len());

            if tabs_len < 2 {
                let Some(client) = self.client.clone() else {
                    return;
                };
                self.workspace.panes[0].tab_index = 0;
                self.workspace.panes[1].tab_index = 1;
                self.workspace.split_mode = self.workspace.last_split;
                self.workspace.active_pane = 1;
                let tx = self.tx.clone();
                let ctx_clone = ctx.clone();
                let lock = self.op_lock.clone();
                self.runtime.spawn(async move {
                    let _guard = lock.lock().await;
                    let res = client
                        .dispatch(Action::TabCreate { path: None })
                        .await
                        .map_err(|e| format!("{e:#}"));
                    let _ = tx.send(AppEvent::Snapshot {
                        pane_id: 1,
                        nav_seq: 0,
                        yank_seq: 0,
                        history: HistoryOp::None,
                        result: Box::new(res),
                    });
                    ctx_clone.request_repaint();
                });
                return;
            }

            let active_tab = self.workspace.panes[0]
                .snapshot
                .as_ref()
                .and_then(|s| s.tabs.iter().find(|t| t.active).map(|t| t.index))
                .unwrap_or(0);
            let second_tab = (active_tab + 1) % tabs_len;
            self.workspace.panes[0].tab_index = active_tab;
            self.workspace.panes[1].tab_index = second_tab;
            self.workspace.split_mode = self.workspace.last_split;

            let Some(client) = self.client.clone() else {
                return;
            };
            let tx = self.tx.clone();
            let ctx_clone = ctx.clone();
            let lock = self.op_lock.clone();
            self.runtime.spawn(async move {
                let _guard = lock.lock().await;
                if let Ok(snap1) = client
                    .dispatch(Action::TabSwitch { index: second_tab })
                    .await
                {
                    let _ = tx.send(AppEvent::Snapshot {
                        pane_id: 1,
                        nav_seq: 0,
                        yank_seq: 0,
                        history: HistoryOp::None,
                        result: Box::new(Ok(snap1)),
                    });
                }
                let res0 = client
                    .dispatch(Action::TabSwitch { index: active_tab })
                    .await
                    .map_err(|e| format!("{e:#}"));
                let _ = tx.send(AppEvent::Snapshot {
                    pane_id: 0,
                    nav_seq: 0,
                    yank_seq: 0,
                    history: HistoryOp::None,
                    result: Box::new(res0),
                });
                ctx_clone.request_repaint();
            });
            return;
        }

        // Collapse split mode back to single pane preserving the focused pane's tab/state.
        if self.workspace.active_pane == 1 {
            let p1_snap = self.workspace.panes[1].snapshot.clone();
            let p1_tab = self.workspace.panes[1].tab_index;
            let p1_filter = self.workspace.panes[1].filter.clone();
            let p1_back = self.workspace.panes[1].history_back.clone();
            let p1_fwd = self.workspace.panes[1].history_forward.clone();
            self.workspace.panes[0].snapshot = p1_snap;
            self.workspace.panes[0].tab_index = p1_tab;
            self.workspace.panes[0].filter = p1_filter;
            self.workspace.panes[0].history_back = p1_back;
            self.workspace.panes[0].history_forward = p1_fwd;
            self.workspace.active_pane = 0;
        }
        self.workspace.split_mode = SplitMode::Single;
        self.schedule_shared_preview(0, ctx);
    }

    /// Flip split orientation between horizontal and vertical, entering split mode if single.
    pub(crate) fn toggle_split_orientation(&mut self, ctx: &egui::Context) {
        if self.workspace.split_mode == SplitMode::Single {
            self.workspace.last_split = if self.workspace.last_split == SplitMode::Horizontal {
                SplitMode::Vertical
            } else {
                SplitMode::Horizontal
            };
            self.toggle_split(ctx);
        } else {
            self.workspace.split_mode = if self.workspace.split_mode == SplitMode::Horizontal {
                SplitMode::Vertical
            } else {
                SplitMode::Horizontal
            };
            self.workspace.last_split = self.workspace.split_mode;
        }
    }

    /// Close `tab_idx` for `pane_id`, updating pane tab indices and collapsing split if needed.
    pub(crate) fn close_tab(&mut self, pane_id: usize, tab_idx: usize, ctx: &egui::Context) {
        let Some(client) = self.client.clone() else {
            return;
        };
        let cur_active = self.workspace.panes[pane_id].tab_index;
        let tx = self.tx.clone();
        let ctx_clone = ctx.clone();
        let lock = self.op_lock.clone();

        // Update pane tab indices optimistically.
        let tabs_len = self.workspace.panes[pane_id]
            .snapshot
            .as_ref()
            .map_or(1, |s| s.tabs.len())
            .saturating_sub(1)
            .max(1);
        for p in &mut self.workspace.panes {
            if p.tab_index >= tabs_len {
                p.tab_index = tabs_len - 1;
            }
        }
        if tabs_len < 2 && self.workspace.split_mode != SplitMode::Single {
            self.workspace.split_mode = SplitMode::Single;
            self.workspace.active_pane = 0;
        }
        let active_pane = self.workspace.active_pane;
        let next_active_tab = self.workspace.panes[active_pane].tab_index;

        self.runtime.spawn(async move {
            let _guard = lock.lock().await;
            let res: anyhow::Result<Snapshot> = async {
                if cur_active != tab_idx {
                    client.dispatch(Action::TabSwitch { index: cur_active }).await?;
                }
                let snap = client.dispatch(Action::TabClose { index: tab_idx }).await?;
                if snap.tabs.iter().find(|t| t.active).map(|t| t.index) != Some(next_active_tab) {
                    return client
                        .dispatch(Action::TabSwitch {
                            index: next_active_tab,
                        })
                        .await;
                }
                Ok(snap)
            }
            .await;
            let _ = tx.send(AppEvent::Snapshot {
                pane_id: active_pane,
                nav_seq: 0,
                yank_seq: 0,
                history: HistoryOp::None,
                result: Box::new(res.map_err(|e| format!("{e:#}"))),
            });
            ctx_clone.request_repaint();
        });
    }

    /// Paste yanked entries into the active pane, prompting on destination conflicts unless `force`.
    pub(crate) fn perform_paste(&mut self, force: bool, ctx: &egui::Context) {
        let pane_id = self.workspace.active_pane;
        let pane = &self.workspace.panes[pane_id];
        let Some(snap) = &pane.snapshot else {
            return;
        };
        if snap.yanked.paths.is_empty() {
            self.show_toast("Nothing yanked to paste", false);
            return;
        }
        if !force {
            let dest = pane.pending_cwd.as_deref().unwrap_or(&snap.cwd);
            let conflicts = find_paste_conflicts(Path::new(dest), &snap.yanked.paths);
            if !conflicts.is_empty() {
                self.modal = Some(ModalState::OverwritePaste {
                    conflicts,
                    copy_to_other_pane: false,
                    dst_pane: pane_id,
                });
                return;
            }
        }
        self.dispatch_pane(pane_id, Action::Paste { force }, HistoryOp::None, ctx);
    }

    /// Copy selected or hovered entries from the active pane to the opposite split pane.
    pub(crate) fn copy_to_other_pane(&mut self, force: bool, ctx: &egui::Context) {
        if self.workspace.split_mode == SplitMode::Single {
            self.show_toast("Open Split Pane first to copy between panes", false);
            return;
        }
        let src = self.workspace.active_pane;
        let dst = self.workspace.inactive_pane_idx();
        let targets = self.workspace.affected_targets(src);
        if targets.is_empty() {
            self.show_toast("Nothing selected to copy", false);
            return;
        }
        let Some(dst_cwd) = self.workspace.panes[dst].snapshot.as_ref().map(|s| s.cwd.clone()) else {
            return;
        };
        if !force {
            let conflicts = find_paste_conflicts(Path::new(&dst_cwd), &targets);
            if !conflicts.is_empty() {
                self.modal = Some(ModalState::OverwritePaste {
                    conflicts,
                    copy_to_other_pane: true,
                    dst_pane: dst,
                });
                return;
            }
        }

        let Some(client) = self.client.clone() else {
            return;
        };
        let src_tab = self.workspace.panes[src].tab_index;
        let dst_tab = self.workspace.panes[dst].tab_index;
        let count = targets.len();
        let tx = self.tx.clone();
        let ctx_clone = ctx.clone();
        let lock = self.op_lock.clone();

        self.runtime.spawn(async move {
            let _guard = lock.lock().await;
            let res: anyhow::Result<()> = async {
                client.dispatch(Action::TabSwitch { index: src_tab }).await?;
                client
                    .dispatch(Action::Yank {
                        cut: false,
                        paths: targets.clone(),
                    })
                    .await?;
                client.dispatch(Action::TabSwitch { index: dst_tab }).await?;
                let dst_snap = client.dispatch(Action::Paste { force }).await?;
                let _ = tx.send(AppEvent::Snapshot {
                    pane_id: dst,
                    nav_seq: 0,
                    yank_seq: 0,
                    history: HistoryOp::None,
                    result: Box::new(Ok(dst_snap)),
                });
                let src_snap = client.dispatch(Action::TabSwitch { index: src_tab }).await?;
                let _ = tx.send(AppEvent::Snapshot {
                    pane_id: src,
                    nav_seq: 0,
                    yank_seq: 0,
                    history: HistoryOp::None,
                    result: Box::new(Ok(src_snap)),
                });
                let _ = tx.send(AppEvent::Toast {
                    text: format!("Copied {count} item(s) to P{}", dst + 1),
                    is_error: false,
                });
                Ok(())
            }
            .await;
            if let Err(err) = res {
                let _ = tx.send(AppEvent::Toast {
                    text: format!("{err:#}"),
                    is_error: true,
                });
            }
            ctx_clone.request_repaint();
        });
    }

    /// Undo the last file operation on the active pane and refresh the inactive split pane if open.
    pub(crate) fn perform_undo(&mut self, ctx: &egui::Context) {
        let Some(client) = self.client.clone() else {
            return;
        };
        let active_id = self.workspace.active_pane;
        let active_tab = self.workspace.panes[active_id].tab_index;
        let split = self.workspace.split_mode != SplitMode::Single;
        let other_id = self.workspace.inactive_pane_idx();
        let other_tab = self.workspace.panes[other_id].tab_index;

        let tx = self.tx.clone();
        let ctx_clone = ctx.clone();
        let lock = self.op_lock.clone();

        self.runtime.spawn(async move {
            let _guard = lock.lock().await;
            if let Err(err) = client
                .dispatch(Action::TabSwitch { index: active_tab })
                .await
            {
                let _ = tx.send(AppEvent::Toast {
                    text: format!("{err:#}"),
                    is_error: true,
                });
                ctx_clone.request_repaint();
                return;
            }
            match client.dispatch(Action::Undo).await {
                Ok(snap) => {
                    let _ = tx.send(AppEvent::Snapshot {
                        pane_id: active_id,
                        nav_seq: 0,
                        yank_seq: 0,
                        history: HistoryOp::None,
                        result: Box::new(Ok(snap)),
                    });
                    if split {
                        if client
                            .dispatch(Action::TabSwitch { index: other_tab })
                            .await
                            .is_ok()
                            && let Ok(other_snap) = client.dispatch(Action::Refresh).await
                        {
                            let _ = tx.send(AppEvent::Snapshot {
                                pane_id: other_id,
                                nav_seq: 0,
                                yank_seq: 0,
                                history: HistoryOp::None,
                                result: Box::new(Ok(other_snap)),
                            });
                        }
                        let _ = client
                            .dispatch(Action::TabSwitch { index: active_tab })
                            .await;
                    }
                }
                Err(err) => {
                    let _ = tx.send(AppEvent::Toast {
                        text: format!("{err:#}"),
                        is_error: true,
                    });
                }
            }
            ctx_clone.request_repaint();
        });
    }

    /// Apply a sort order (and paired linemode when applicable) to the active pane.
    pub(crate) fn apply_sort(&mut self, by: &str, reverse: bool, ctx: &egui::Context) {
        let pane_id = self.workspace.active_pane;
        let dir_first = self.workspace.panes[pane_id]
            .snapshot
            .as_ref()
            .is_none_or(|s| s.pref.sort_dir_first);
        let paired_linemode = match by {
            "mtime" => Some("mtime".to_owned()),
            "btime" => Some("btime".to_owned()),
            "size" => Some("size".to_owned()),
            _ => None,
        };
        let Some((client, switch_to)) = self.ensure_tab_prefix(pane_id) else {
            return;
        };
        let by_owned = by.to_owned();
        let nav_seq = self.workspace.panes[pane_id].nav_seq;
        self.spawn_yazi(pane_id, nav_seq, HistoryOp::None, ctx, async move {
            if let Some(tab) = switch_to {
                client.dispatch(Action::TabSwitch { index: tab }).await?;
            }
            if let Some(lm) = paired_linemode {
                let _ = client.dispatch(Action::Linemode { mode: lm }).await;
            }
            client
                .dispatch(Action::Sort {
                    by: by_owned,
                    reverse,
                    dir_first,
                })
                .await
        });
    }

    /// Set the active pane's linemode display field.
    pub(crate) fn set_linemode(&mut self, mode: &str, ctx: &egui::Context) {
        let pane_id = self.workspace.active_pane;
        self.dispatch_pane(
            pane_id,
            Action::Linemode {
                mode: mode.to_owned(),
            },
            HistoryOp::None,
            ctx,
        );
    }

    /// Jump to the next or previous visible entry matching `query`.
    pub(crate) fn jump_to_find_match(
        &mut self,
        query: &str,
        previous: bool,
        skip_current: bool,
        ctx: &egui::Context,
    ) {
        let q = query.trim();
        if q.is_empty() {
            return;
        }
        let pane_id = self.workspace.active_pane;
        let visible = self.workspace.panes[pane_id].visible_entries();
        if visible.is_empty() {
            return;
        }
        let cur_orig = self.workspace.panes[pane_id]
            .snapshot
            .as_ref()
            .map_or(0, |s| s.cursor);
        let cur_pos = visible
            .iter()
            .position(|(orig, _)| *orig == cur_orig)
            .unwrap_or(0);
        let len = visible.len();
        let start = if skip_current { 1 } else { 0 };
        for step in start..len + start {
            let v_idx = if previous {
                (cur_pos + len - (step % len)) % len
            } else {
                (cur_pos + step) % len
            };
            let (orig_idx, entry) = &visible[v_idx];
            if glaza_preview::yazi_smart_matches(&entry.name, q) {
                let target = *orig_idx;
                self.move_cursor_to(pane_id, target, ctx);
                return;
            }
        }
        self.show_toast(format!("Pattern not found: {query}"), false);
    }

    /// Enter a hovered directory, extract an archive, or open a file via opener rules or OS default.
    pub(crate) fn open_hovered_or_selected(&mut self, pane_id: usize, ctx: &egui::Context) {
        let Some(entry) = self.workspace.panes[pane_id].hovered_entry().cloned() else {
            return;
        };
        if entry.dir {
            self.browse_pane(pane_id, Some(entry.path), HistoryOp::Push, ctx);
            return;
        }
        if is_archive_path(Path::new(&entry.path)) {
            self.show_toast(format!("Extracting {}…", entry.name), false);
            self.dispatch_pane(
                pane_id,
                Action::Extract { path: entry.path },
                HistoryOp::None,
                ctx,
            );
            return;
        }
        let selected = self.workspace.affected_targets(pane_id);
        let cwd = self.workspace.panes[pane_id]
            .snapshot
            .as_ref()
            .map(|s| s.cwd.clone())
            .unwrap_or_else(|| "/".to_owned());
        // If user configured a non-blocking [open] rule in yazi.toml, honor it; otherwise use OS default.
        let openers = self
            .yazi_config
            .matching_openers_for_path(Path::new(&entry.path), entry.dir);
        if !self.yazi_config.open_rules.is_empty()
            && let Some((_, rule)) = openers.into_iter().find(|(_, r)| !r.block)
        {
            let cmd = expand_yazi_command(&rule.run, Some(&entry.path), &selected, &cwd);
            let task_id = self
                .tasks
                .record(format!("Open: {}", rule.label()), TaskStatus::Running, None);
            let tx = self.tx.clone();
            let ctx_clone = ctx.clone();
            self.runtime.spawn(async move {
                let res = run_shell_command(&cmd, Path::new(&cwd))
                    .await
                    .map_err(|e| format!("{e:#}"));
                let _ = tx.send(AppEvent::ShellFinished {
                    task_id,
                    interactive: false,
                    result: res,
                });
                ctx_clone.request_repaint();
            });
            self.show_toast(
                format!("Opened {} via {}", entry.name, rule.label()),
                false,
            );
            return;
        }

        if let Err(err) = open_with_default(&entry.path) {
            self.show_toast(format!("{err:#}"), true);
        } else {
            self.show_toast(format!("Opened {}", entry.name), false);
        }
    }

    /// Open the "Open With" modal populated with configured openers and system applications for `entry`.
    pub(crate) fn open_with_modal(&mut self, entry: &Entry) {
        let p = Path::new(&entry.path);
        let openers = self.yazi_config.matching_openers_for_path(p, entry.dir);
        let apps = list_applications_for_path(p);
        self.modal = Some(ModalState::OpenWith {
            path: entry.path.clone(),
            name: entry.name.clone(),
            openers,
            apps,
            custom_cmd: String::new(),
            focus_requested: true,
        });
    }

    /// Activate `entry` (browse into directories, otherwise open).
    pub(crate) fn activate_entry(&mut self, entry: &Entry, pane_id: usize, ctx: &egui::Context) {
        if entry.dir {
            self.browse_pane(pane_id, Some(entry.path.clone()), HistoryOp::Push, ctx);
        } else {
            self.open_hovered_or_selected(pane_id, ctx);
        }
    }

    /// Expand and execute a shell command asynchronously in the active pane's working directory.
    pub(crate) fn spawn_shell_task(
        &mut self,
        raw_cmd: String,
        interactive: bool,
        ctx: &egui::Context,
    ) {
        let pane_id = self.workspace.active_pane;
        let hovered = self.workspace.panes[pane_id]
            .hovered_entry()
            .map(|e| e.path.clone());
        let selected = self.workspace.affected_targets(pane_id);
        let cwd = self.workspace.panes[pane_id]
            .snapshot
            .as_ref()
            .map(|s| s.cwd.clone())
            .unwrap_or_else(|| "/".to_owned());
        let expanded = expand_yazi_command(&raw_cmd, hovered.as_deref(), &selected, &cwd);
        let task_id = self
            .tasks
            .record(format!("Shell: {raw_cmd}"), TaskStatus::Running, None);
        let tx = self.tx.clone();
        let ctx_clone = ctx.clone();
        self.runtime.spawn(async move {
            let res = run_shell_command(&expanded, Path::new(&cwd))
                .await
                .map_err(|e| format!("{e:#}"));
            let _ = tx.send(AppEvent::ShellFinished {
                task_id,
                interactive,
                result: res,
            });
            ctx_clone.request_repaint();
        });
    }

    /// Toggle macOS system Quick Look (`qlmanage -p`) when explicitly invoked via a custom rule.
    pub(crate) fn trigger_system_quick_look(&mut self) {
        let Some(entry) = self.workspace.active_pane().hovered_entry().cloned() else {
            return;
        };
        match toggle_quick_look(&self.system_quicklook, &entry.path) {
            Ok("opened") => self.show_toast(format!("System Quick Look: {}", entry.name), false),
            Ok("closed") => self.show_toast("System Quick Look closed", false),
            Ok(_) => self.show_toast("System Quick Look is only available on macOS", true),
            Err(e) => self.show_toast(format!("{e:#}"), true),
        }
    }

    /// Cancels any in-flight Quick Look background worker so late responses cannot fire.
    pub(crate) fn cancel_quick_look_loads(&mut self) {
        self.ql_seq = self.ql_seq.wrapping_add(1);
        self.latest_ql_seq.store(self.ql_seq, Ordering::Relaxed);
    }

    /// Toggle Glaza's built-in Quick Look window for the active pane's hovered entry.
    pub(crate) fn trigger_quick_look(&mut self, ctx: &egui::Context) {
        if let Some(ModalState::QuickLook(ql)) = &mut self.modal {
            if ql.is_dirty() && !ql.confirm_discard {
                ql.confirm_discard = true;
                return;
            }
            self.cancel_quick_look_loads();
            self.modal = None;
            return;
        }
        let Some(entry) = self.workspace.active_pane().hovered_entry().cloned() else {
            return;
        };
        self.open_quick_look_for_entry(&entry, ctx);
    }

    /// Populates `ql` for `entry`, reusing exact cached/live previews when warm and never leaking
    /// stale previous-file `PreviewState` during cursor debounce or asynchronous loads.
    pub(crate) fn load_quick_look_into(
        &mut self,
        ql: &mut QuickLookState,
        entry: &Entry,
        ctx: &egui::Context,
    ) {
        self.ql_seq = self.ql_seq.wrapping_add(1);
        let seq = self.ql_seq;
        self.latest_ql_seq.store(seq, Ordering::Relaxed);
        *ql = QuickLookState::new_loading_with_seq(entry, seq);

        let max_mb = self.glaza_config.ui.effective_quicklook_max_mb();
        let limits = PreviewLimits::for_quicklook(max_mb);

        let show_hidden = self
            .workspace
            .active_pane()
            .snapshot
            .as_ref()
            .is_some_and(|s| s.pref.show_hidden);

        let cache_exact_usable = |data: &PreviewData| match data {
            // Do not reuse a Binary fallback from the 24 MB side pane when Quick Look allows larger files,
            // and reload binary hex dumps when Quick Look allows more prefix bytes than the side pane.
            PreviewData::Binary {
                total_bytes, bytes, ..
            } => {
                *total_bytes > limits.max_image_bytes
                    && bytes.len() >= (*total_bytes as usize).min(limits.max_hex_bytes)
            }
            PreviewData::Image {
                orig_width,
                orig_height,
                tex_width,
                tex_height,
                total_bytes,
                ..
            }
            | PreviewData::Video {
                orig_width,
                orig_height,
                tex_width,
                tex_height,
                total_bytes,
                ..
            } => {
                if *total_bytes > limits.max_image_bytes
                    && matches!(data, PreviewData::Image { .. })
                {
                    return false;
                }
                let orig_max = (*orig_width).max(*orig_height);
                let tex_max = (*tex_width).max(*tex_height);
                // Reusable without reload when already at native pixels or at Quick Look resolution.
                orig_max <= tex_max || tex_max >= limits.max_image_dim as usize
            }
            PreviewData::Pdf {
                tex_width,
                tex_height,
                ..
            } => (*tex_width).max(*tex_height) >= limits.max_pdf_dim as usize,
            PreviewData::Text {
                truncated: true,
                total_bytes,
                ..
            }
            | PreviewData::Document {
                truncated: true,
                total_bytes,
                ..
            } => *total_bytes <= limits.max_text_bytes as u64,
            _ => true,
        };

        let cached_entry = self.preview.cache.iter().find(|c| {
            c.path == entry.path && c.mtime == entry.mtime && c.show_hidden == show_hidden
        });
        let cached_hit = cached_entry.map(|c| (c.data.clone(), c.texture.clone()));

        let live_hit = if cached_hit.is_none()
            && self
                .workspace
                .active_pane()
                .hovered_entry()
                .is_some_and(|h| h.path == entry.path)
            && let PreviewState::Loaded {
                path: loaded_path,
                mtime: loaded_mtime,
                show_hidden: loaded_hidden,
                data,
                texture,
                ..
            } = &self.preview.state
            && *loaded_path == entry.path
            && *loaded_mtime == entry.mtime
            && *loaded_hidden == show_hidden
        {
            Some((data.clone(), texture.clone()))
        } else {
            None
        };

        if let Some((data, texture)) = cached_hit.or(live_hit) {
            if cache_exact_usable(&data) {
                ql.apply_preview(data, texture, entry.size);
                return;
            }
            // If we have a lower-res 640px preview texture for the exact same file, show it
            // immediately while Quick Look decodes the crisp 1280px texture in the background.
            if data.raster_dimensions().is_some() && texture.is_some() {
                ql.apply_preview(data, texture, entry.size);
            }
        }

        let path = entry.path.clone();
        let fallback_bytes = entry.size;
        let tx = self.tx.clone();
        let ctx_clone = ctx.clone();
        let latest_ql = self.latest_ql_seq.clone();
        self.runtime.spawn(async move {
            let res = read_preview_with_limits(&path, show_hidden, seq, Some(latest_ql), limits)
                .await
                .map_err(|e| format!("{e:#}"));
            let _ = tx.send(AppEvent::QuickLookLoaded {
                seq,
                path,
                fallback_bytes,
                result: Box::new(res),
            });
            ctx_clone.request_repaint();
        });
    }

    /// Opens the Quick Look modal for `entry`.
    pub(crate) fn open_quick_look_for_entry(&mut self, entry: &Entry, ctx: &egui::Context) {
        let mut ql = QuickLookState::new_loading(entry);
        self.load_quick_look_into(&mut ql, entry, ctx);
        self.modal = Some(ModalState::QuickLook(Box::new(ql)));
    }

    /// Queues an asynchronous high-DPI render for 1-based `target_page` without cancelling
    /// sibling visible pages of the currently open PDF document.
    pub(crate) fn request_quick_look_pdf_page(
        &mut self,
        ql: &mut QuickLookState,
        target_page: usize,
        ctx: &egui::Context,
    ) {
        if ql.pdf_pages.contains_key(&target_page) || !ql.pdf_pending.insert(target_page) {
            return;
        }
        let seq = ql.seq;
        let max_mb = self.glaza_config.ui.effective_quicklook_max_mb();
        let limits = PreviewLimits::for_quicklook(max_mb);
        let path = ql.path.clone();
        let source_pdf_bytes = match ql.data.as_ref() {
            PreviewData::Pdf {
                source_pdf_bytes, ..
            } => source_pdf_bytes.clone(),
            _ => None,
        };
        let tx = self.tx.clone();
        let ctx_clone = ctx.clone();
        let latest_ql = self.latest_ql_seq.clone();
        self.runtime.spawn(async move {
            let res = read_pdf_page_from_source(
                &path,
                source_pdf_bytes,
                target_page,
                seq,
                Some(latest_ql),
                limits,
            )
            .await
            .map_err(|e| format!("{e:#}"));
            let _ = tx.send(AppEvent::QuickLookPdfPageLoaded {
                seq,
                path,
                page: target_page,
                result: Box::new(res),
            });
            ctx_clone.request_repaint();
        });
    }

    /// Returns `(has_prev, has_next)` for stepping through visible pane entries inside Quick Look.
    pub(crate) fn quick_look_nav_bounds(&self, current_path: &str) -> (bool, bool) {
        let visible = self.workspace.active_pane().visible_entries();
        let Some(pos) = visible.iter().position(|(_, e)| e.path == current_path) else {
            return (false, false);
        };
        (pos > 0, pos + 1 < visible.len())
    }

    /// Steps Quick Look to the previous (`-1`) or next (`+1`) visible entry in the active pane.
    pub(crate) fn step_quick_look(
        &mut self,
        ql: &mut QuickLookState,
        delta: isize,
        ctx: &egui::Context,
    ) {
        if ql.is_dirty() {
            ql.confirm_discard = true;
            return;
        }
        let pane_id = self.workspace.active_pane;
        let next = {
            let visible = self.workspace.panes[pane_id].visible_entries();
            let Some(pos) = visible.iter().position(|(_, e)| e.path == ql.path) else {
                return;
            };
            let target = pos as isize + delta;
            if target < 0 || target as usize >= visible.len() {
                return;
            }
            let (orig_idx, entry) = visible[target as usize];
            (orig_idx, entry.clone())
        };
        self.move_cursor_to(pane_id, next.0, ctx);
        self.load_quick_look_into(ql, &next.1, ctx);
    }

    /// Saves Quick Look's editable text buffer back to disk and refreshes the preview cache/pane.
    pub(crate) fn save_quick_look(&mut self, ql: &mut QuickLookState, ctx: &egui::Context) {
        let Some(content) = ql.text_buffer.clone() else {
            return;
        };
        match fs::write(&ql.path, content.as_bytes()) {
            Ok(()) => {
                ql.total_bytes = content.len() as u64;
                ql.text_original = content;
                ql.save_error = None;
                ql.confirm_discard = false;
                ql.save_flash_until = Some(Instant::now() + Duration::from_secs(2));
                self.preview.invalidate_path(&ql.path);
                let pane_id = self.workspace.active_pane;
                self.dispatch_pane(pane_id, Action::Refresh, HistoryOp::None, ctx);
                self.schedule_shared_preview(0, ctx);
            }
            Err(err) => {
                ql.save_error = Some(format!("Save failed: {err}"));
            }
        }
    }
}
