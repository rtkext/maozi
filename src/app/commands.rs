use super::MaoziApp;
use crate::state::{
    AppEvent, CustomRuleDraft, HistoryOp, ModalState, PreviewState, SearchMode, SettingsTab,
    SplitMode, SpotModalState, TaskStatus,
};
use eframe::egui;
use maozi_keymap::{ActionId, map_yazi_run_to_action};
use maozi_platform::{is_archive_path, open_shell_in_terminal, query_zoxide};
use maozi_preview::{guess_mime_for_path, list_fzf_candidates, read_metadata};
use maozi_yazi::{Action, Entry, PluginBridgeRequest};
use maozi_yazi_config::{
    NativeTrashBackend, expand_yazi_command, parse_yazi_shell_run, split_command_args,
};
use std::{path::Path, sync::atomic::Ordering};

impl MaoziApp {
    /// Opens the Spot metadata modal for `entry`, asynchronously invoking any matching Yazi spotter plugin.
    pub(crate) fn open_spot_modal(&mut self, entry: &Entry, ctx: &egui::Context) {
        let meta = read_metadata(&entry.path, entry.perm.as_deref()).ok();
        let mime = guess_mime_for_path(Path::new(&entry.path), entry.dir);
        let spot_rule = self
            .yazi_config
            .matching_spotter_for(Path::new(&entry.path), entry.dir, mime)
            .map(|r| r.run.clone());
        let spot_loading = spot_rule.is_some() && self.client.is_some();
        self.modal = Some(ModalState::Spot(Box::new(SpotModalState {
            entry: entry.clone(),
            meta,
            plugin_name: None,
            plugin_rows: Vec::new(),
            plugin_lines: Vec::new(),
            spot_loading,
        })));
        if let (Some(rule_run), Some(client)) = (spot_rule, self.client.clone()) {
            let plugin_name = rule_run
                .split_whitespace()
                .next()
                .unwrap_or(&rule_run)
                .to_owned();
            let path = entry.path.clone();
            let tx = self.tx.clone();
            let ctx_clone = ctx.clone();
            self.runtime.spawn(async move {
                let res = client
                    .run_plugin_bridge(PluginBridgeRequest {
                        mode: "spot",
                        plugin_run: &rule_run,
                        path: &path,
                        mime,
                        cols: 72,
                        rows: 24,
                        skip: 0,
                    })
                    .await
                    .map_err(|e| format!("{e:#}"));
                let _ = tx.send(AppEvent::SpotPluginLoaded {
                    path,
                    plugin: plugin_name,
                    result: res,
                });
                ctx_clone.request_repaint();
            });
        }
    }

    /// Resolves the deletion action for `ActionId::Trash` (`native-trash.yazi` when enabled, or Yazi `remove`).
    pub(crate) fn resolve_trash_action(&self) -> Action {
        let mode = self.maozi_config.plugins.native_trash;
        if !mode.is_off()
            && self.yazi_config.is_plugin_enabled("native-trash")
            && self.yazi_config.installed_plugin("native-trash").is_some()
        {
            Action::Plugin {
                name: "native-trash".to_owned(),
                args: mode.plugin_args(),
            }
        } else {
            Action::Remove { permanently: false }
        }
    }

    /// Invoke an installed Yazi functional plugin (`M:entry`) via `ya exec plugin`.
    pub(crate) fn run_yazi_plugin(
        &mut self,
        name: &str,
        mut args: Vec<String>,
        ctx: &egui::Context,
    ) {
        if !self.yazi_config.is_plugin_enabled(name) {
            self.show_toast(
                format!("Plugin '{name}' is disabled in Maozi settings"),
                true,
            );
            return;
        }
        if name == "native-trash"
            && args.is_empty()
            && self.maozi_config.plugins.native_trash == NativeTrashBackend::Finder
        {
            args = self.maozi_config.plugins.native_trash.plugin_args();
        }
        let pane_id = self.workspace.active_pane;
        self.dispatch_pane(
            pane_id,
            Action::Plugin {
                name: name.to_owned(),
                args,
            },
            HistoryOp::None,
            ctx,
        );
    }

    /// Invoke a custom Lua command registered via `_G.maozi.register_command`.
    pub(crate) fn run_lua_command(
        &mut self,
        name: &str,
        args: Vec<String>,
        ctx: &egui::Context,
    ) {
        let pane_id = self.workspace.active_pane;
        self.dispatch_pane(
            pane_id,
            Action::LuaCommand {
                name: name.to_owned(),
                args,
            },
            HistoryOp::None,
            ctx,
        );
    }

    /// Execute a sequence of custom Yazi `run` strings bound in `keymap.toml`.
    pub(crate) fn execute_custom_yazi_runs(&mut self, runs: &[String], ctx: &egui::Context) {
        for raw in runs {
            let cmd = raw.trim();
            if cmd.is_empty() || cmd == "noop" {
                continue;
            }
            if let Some(act) = map_yazi_run_to_action(&[cmd.to_owned()]) {
                self.execute_action(act, ctx);
                continue;
            }
            let pane_id = self.workspace.active_pane;
            let tokens = split_command_args(cmd);
            let Some(head) = tokens.first().map(String::as_str) else {
                continue;
            };
            let rest: Vec<&str> = tokens.iter().skip(1).map(String::as_str).collect();
            match head {
                "maozi:system_quick_look" => {
                    self.trigger_system_quick_look();
                }
                "maozi:lua" => {
                    if let Some(cmd_name) = rest.first() {
                        let args = rest.iter().skip(1).map(|s| (*s).to_owned()).collect();
                        self.run_lua_command(cmd_name, args, ctx);
                    }
                }
                "plugin" => {
                    if let Some(plugin_name) = rest.first() {
                        let args = rest.iter().skip(1).map(|s| (*s).to_owned()).collect();
                        self.run_yazi_plugin(plugin_name, args, ctx);
                    }
                }
                "cd" => {
                    if let Some(arg) = rest.iter().find(|a| !a.starts_with('-')) {
                        let target = self.expand_home_path(arg);
                        self.browse_pane(pane_id, Some(target), HistoryOp::Push, ctx);
                    }
                }
                "linemode" => {
                    if let Some(mode) = rest.first() {
                        self.dispatch_pane(
                            pane_id,
                            Action::Linemode {
                                mode: (*mode).to_owned(),
                            },
                            HistoryOp::None,
                            ctx,
                        );
                    }
                }
                "sort" => {
                    if let Some(by) = rest.first() {
                        let rev = rest.contains(&"--reverse") || rest.contains(&"--reverse=yes");
                        self.apply_sort(by, rev, ctx);
                    }
                }
                "hidden" => {
                    let mode = rest.first().map(|s| (*s).to_owned());
                    self.dispatch_pane(pane_id, Action::Hidden { mode }, HistoryOp::None, ctx);
                }
                "tab_switch" => {
                    if let Some(Ok(idx)) = rest.first().map(|s| s.parse::<usize>()) {
                        let tabs_len = self.workspace.panes[pane_id]
                            .snapshot
                            .as_ref()
                            .map_or(0, |s| s.tabs.len());
                        if idx < tabs_len {
                            self.workspace.panes[pane_id].tab_index = idx;
                            self.dispatch_pane(
                                pane_id,
                                Action::TabSwitch { index: idx },
                                HistoryOp::None,
                                ctx,
                            );
                        }
                    }
                }
                "shell" => {
                    if let Some((script, block)) = parse_yazi_shell_run(cmd) {
                        if split_command_args(&script)
                            .first()
                            .is_some_and(|bin| bin == "qlmanage")
                        {
                            self.trigger_system_quick_look();
                            continue;
                        }
                        let cwd = self.workspace.panes[pane_id]
                            .snapshot
                            .as_ref()
                            .map(|s| s.cwd.clone())
                            .unwrap_or_else(maozi_platform::default_root_dir);
                        let hovered = self.workspace.panes[pane_id]
                            .hovered_entry()
                            .map(|e| e.path.clone());
                        let selected = self.workspace.affected_targets(pane_id);
                        let expanded =
                            expand_yazi_command(&script, hovered.as_deref(), &selected, &cwd);
                        let needs_tty = block
                            && ["fzf", "trash-restore", "vim", "nvim", "vi", "nano", "less", "htop", "btop"]
                                .iter()
                                .any(|tool| expanded.contains(tool));
                        if needs_tty {
                            let term = self.maozi_config.ui.effective_terminal_app().to_owned();
                            if let Err(e) =
                                open_shell_in_terminal(&expanded, Path::new(&cwd), Some(&term))
                            {
                                self.show_toast(format!("{e:#}"), true);
                            }
                        } else if block {
                            self.modal = Some(ModalState::Shell {
                                cmd: expanded.clone(),
                                interactive: true,
                                running: true,
                                exit_code: None,
                                output: None,
                                focus_requested: false,
                            });
                            self.spawn_shell_task(expanded, true, ctx);
                        } else {
                            self.spawn_shell_task(expanded, false, ctx);
                        }
                    }
                }
                _ => {
                    self.dispatch_pane(pane_id, Action::YaziExec { args: tokens }, HistoryOp::None, ctx);
                }
            }
        }
    }

    /// Execute a built-in Maozi `ActionId` on the active pane or global UI state.
    pub(crate) fn execute_action(&mut self, action_id: ActionId, ctx: &egui::Context) {
        let pane_id = self.workspace.active_pane;
        match action_id {
            ActionId::CursorDown
            | ActionId::CursorUp
            | ActionId::HalfPageUp
            | ActionId::HalfPageDown
            | ActionId::Leave
            | ActionId::EnterOrOpen
            | ActionId::EnterDir
            | ActionId::OpenSelected
            | ActionId::OpenInteractive
            | ActionId::Top
            | ActionId::Bottom
            | ActionId::HistoryBack
            | ActionId::HistoryForward
            | ActionId::GoHome
            | ActionId::GoConfig
            | ActionId::GoDownloads
            | ActionId::GoRoot
            | ActionId::EditPath
            | ActionId::QuickLook
            | ActionId::PreviewDown
            | ActionId::PreviewUp => self.exec_nav_action(pane_id, action_id, ctx),

            ActionId::SelectToggle
            | ActionId::VisualMode
            | ActionId::DeselectAll
            | ActionId::SelectAll
            | ActionId::SelectInvert
            | ActionId::Yank
            | ActionId::Cut
            | ActionId::Unyank
            | ActionId::Paste
            | ActionId::PasteForce => self.exec_selection_action(pane_id, action_id, ctx),

            ActionId::Create
            | ActionId::Rename
            | ActionId::Trash
            | ActionId::DeletePermanent
            | ActionId::Undo
            | ActionId::CopyPath
            | ActionId::CopyDir
            | ActionId::CopyName
            | ActionId::CopyNameNoExt
            | ActionId::CopyToOtherPane => self.exec_file_action(pane_id, action_id, ctx),

            ActionId::ToggleHidden
            | ActionId::FindNext
            | ActionId::FindPrev
            | ActionId::FindNextMatch
            | ActionId::FindPrevMatch
            | ActionId::Filter
            | ActionId::Search
            | ActionId::SearchContent
            | ActionId::Zoxide
            | ActionId::Fzf
            | ActionId::SortMtime
            | ActionId::SortMtimeRev
            | ActionId::SortBtime
            | ActionId::SortBtimeRev
            | ActionId::SortExt
            | ActionId::SortExtRev
            | ActionId::SortAlpha
            | ActionId::SortAlphaRev
            | ActionId::SortNatural
            | ActionId::SortNaturalRev
            | ActionId::SortSize
            | ActionId::SortSizeRev
            | ActionId::LinemodeSize
            | ActionId::LinemodePerms
            | ActionId::LinemodeBtime
            | ActionId::LinemodeMtime
            | ActionId::LinemodeOwner
            | ActionId::LinemodeNone => self.exec_search_sort_action(pane_id, action_id, ctx),

            ActionId::TabNew
            | ActionId::TabClose
            | ActionId::TabPrev
            | ActionId::TabNext
            | ActionId::SplitToggle
            | ActionId::SplitOrientation
            | ActionId::SplitFocus
            | ActionId::TogglePreview => self.exec_tab_pane_action(pane_id, action_id, ctx),

            ActionId::Refresh
            | ActionId::ShellBg
            | ActionId::ShellInteractive
            | ActionId::Spot
            | ActionId::TasksShow
            | ActionId::Escape
            | ActionId::Help
            | ActionId::Quit
            | ActionId::QuitNoCwd => self.exec_system_action(pane_id, action_id, ctx),
        }
    }

    fn exec_nav_action(&mut self, pane_id: usize, action_id: ActionId, ctx: &egui::Context) {
        match action_id {
            ActionId::CursorDown => self.move_visible_by(1, ctx),
            ActionId::CursorUp => self.move_visible_by(-1, ctx),
            ActionId::HalfPageUp => self.move_visible_by(-12, ctx),
            ActionId::HalfPageDown => self.move_visible_by(12, ctx),
            ActionId::Leave => {
                if self.workspace.panes[pane_id]
                    .snapshot
                    .as_ref()
                    .is_some_and(|s| s.parent.is_some())
                {
                    self.dispatch_pane(pane_id, Action::Leave, HistoryOp::Push, ctx);
                }
            }
            ActionId::EnterOrOpen | ActionId::OpenSelected => {
                self.open_hovered_or_selected(pane_id, ctx);
            }
            ActionId::EnterDir => {
                if let Some(entry) = self.workspace.panes[pane_id].hovered_entry().cloned() {
                    if entry.dir {
                        self.browse_pane(pane_id, Some(entry.path), HistoryOp::Push, ctx);
                    } else if is_archive_path(Path::new(&entry.path)) {
                        self.show_toast(format!("Extracting {}…", entry.name), false);
                        self.dispatch_pane(
                            pane_id,
                            Action::Extract { path: entry.path },
                            HistoryOp::None,
                            ctx,
                        );
                    }
                }
            }
            ActionId::OpenInteractive => {
                if let Some(entry) = self.workspace.panes[pane_id].hovered_entry().cloned() {
                    self.open_with_modal(&entry);
                }
            }
            ActionId::Top => {
                if let Some((first_idx, _)) = self.workspace.panes[pane_id].visible_entries().first()
                {
                    let idx = *first_idx;
                    self.move_cursor_to(pane_id, idx, ctx);
                }
            }
            ActionId::Bottom => {
                if let Some((last_idx, _)) = self.workspace.panes[pane_id].visible_entries().last()
                {
                    let idx = *last_idx;
                    self.move_cursor_to(pane_id, idx, ctx);
                }
            }
            ActionId::HistoryBack => {
                if let Some(target) = self.workspace.panes[pane_id].history_back.pop_back() {
                    if let Some(cur) = self.workspace.panes[pane_id]
                        .snapshot
                        .as_ref()
                        .map(|s| s.cwd.clone())
                    {
                        self.workspace.panes[pane_id].history_forward.push(cur);
                    }
                    self.browse_pane(pane_id, Some(target), HistoryOp::None, ctx);
                }
            }
            ActionId::HistoryForward => {
                if let Some(target) = self.workspace.panes[pane_id].history_forward.pop() {
                    if let Some(cur) = self.workspace.panes[pane_id]
                        .snapshot
                        .as_ref()
                        .map(|s| s.cwd.clone())
                    {
                        self.workspace.panes[pane_id].history_back.push_back(cur);
                    }
                    self.browse_pane(pane_id, Some(target), HistoryOp::None, ctx);
                }
            }
            ActionId::GoHome => {
                if let Some(home) = self.home_dir.clone() {
                    self.browse_pane(pane_id, Some(home), HistoryOp::Push, ctx);
                }
            }
            ActionId::GoConfig => {
                if let Some(dir) = maozi_platform::user_config_base_dir()
                    && dir.is_dir()
                {
                    let target = dir.to_string_lossy().into_owned();
                    self.browse_pane(pane_id, Some(target), HistoryOp::Push, ctx);
                }
            }
            ActionId::GoDownloads => {
                let target = self.expand_home_path("~/Downloads");
                if Path::new(&target).is_dir() {
                    self.browse_pane(pane_id, Some(target), HistoryOp::Push, ctx);
                }
            }
            ActionId::GoRoot => {
                self.browse_pane(
                    pane_id,
                    Some(maozi_platform::default_root_dir()),
                    HistoryOp::Push,
                    ctx,
                );
            }
            ActionId::EditPath => {
                if let Some(cwd) = self.workspace.panes[pane_id]
                    .snapshot
                    .as_ref()
                    .map(|s| s.cwd.clone())
                {
                    self.nav_input.path_input = cwd;
                    self.nav_input.editing_path = true;
                    self.nav_input.request_path_focus = true;
                }
            }
            ActionId::QuickLook => self.trigger_quick_look(ctx),
            ActionId::PreviewDown => self.preview.scroll_delta += 140.0,
            ActionId::PreviewUp => self.preview.scroll_delta -= 140.0,
            _ => unreachable!("handled by domain router"),
        }
    }

    fn exec_selection_action(&mut self, pane_id: usize, action_id: ActionId, ctx: &egui::Context) {
        match action_id {
            ActionId::SelectToggle => {
                self.dispatch_pane(pane_id, Action::Toggle { state: None }, HistoryOp::None, ctx);
                self.move_visible_by(1, ctx);
            }
            ActionId::VisualMode => {
                let pane = &mut self.workspace.panes[pane_id];
                if pane.visual_anchor.is_some() {
                    pane.visual_anchor = None;
                    self.show_toast("Visual selection kept", false);
                } else if let Some(snap) = pane.snapshot.as_mut()
                    && !snap.files.is_empty()
                {
                    let snap = std::sync::Arc::make_mut(snap);
                    let cur = snap.cursor.min(snap.files.len() - 1);
                    pane.visual_anchor = Some(cur);
                    let path = snap.files[cur].path.clone();
                    if !snap.selected.contains(&path) {
                        snap.selected.push(path);
                    }
                    self.dispatch_pane(
                        pane_id,
                        Action::Toggle {
                            state: Some("on".into()),
                        },
                        HistoryOp::None,
                        ctx,
                    );
                    self.show_toast("VISUAL mode (Esc or v to exit)", false);
                }
            }
            ActionId::DeselectAll => {
                self.workspace.panes[pane_id].visual_anchor = None;
                self.dispatch_pane(pane_id, Action::ClearSelect, HistoryOp::None, ctx);
            }
            ActionId::SelectAll => {
                self.workspace.panes[pane_id].visual_anchor = None;
                self.dispatch_pane(
                    pane_id,
                    Action::ToggleAll {
                        state: Some("on".into()),
                    },
                    HistoryOp::None,
                    ctx,
                );
            }
            ActionId::SelectInvert => {
                self.workspace.panes[pane_id].visual_anchor = None;
                self.dispatch_pane(
                    pane_id,
                    Action::ToggleAll { state: None },
                    HistoryOp::None,
                    ctx,
                );
            }
            ActionId::Yank | ActionId::Cut => {
                let cut = action_id == ActionId::Cut;
                let targets = self.workspace.affected_targets(pane_id);
                {
                    let pane = &mut self.workspace.panes[pane_id];
                    pane.visual_anchor = None;
                    pane.yank_seq += 1;
                    pane.bump_nav_seq();
                    if let Some(snap) = pane.snapshot.as_mut()
                        && !targets.is_empty()
                    {
                        std::sync::Arc::make_mut(snap).yanked = maozi_yazi::YankedState {
                            is_cut: cut,
                            paths: targets.clone(),
                        };
                    }
                }
                self.dispatch_pane(
                    pane_id,
                    Action::Yank {
                        cut,
                        paths: targets,
                    },
                    HistoryOp::None,
                    ctx,
                );
                self.show_toast(
                    if cut {
                        "Marked for cut"
                    } else {
                        "Yanked to clipboard"
                    },
                    false,
                );
            }
            ActionId::Unyank => {
                let pane = &mut self.workspace.panes[pane_id];
                pane.yank_seq += 1;
                if let Some(snap) = pane.snapshot.as_mut() {
                    std::sync::Arc::make_mut(snap).yanked = maozi_yazi::YankedState::default();
                }
                self.dispatch_pane(pane_id, Action::Unyank, HistoryOp::None, ctx);
                self.show_toast("Cleared yank", false);
            }
            ActionId::Paste => self.perform_paste(false, ctx),
            ActionId::PasteForce => self.perform_paste(true, ctx),
            _ => unreachable!("handled by domain router"),
        }
    }

    fn exec_file_action(&mut self, pane_id: usize, action_id: ActionId, ctx: &egui::Context) {
        match action_id {
            ActionId::Create => {
                self.modal = Some(ModalState::Create {
                    input: String::new(),
                    focus_requested: true,
                });
            }
            ActionId::Rename => {
                if let Some(snap) = &self.workspace.panes[pane_id].snapshot
                    && snap.selected.len() > 1
                {
                    let items = snap
                        .selected
                        .iter()
                        .map(|p| {
                            let name = Path::new(p)
                                .file_name()
                                .and_then(|n| n.to_str())
                                .unwrap_or(p)
                                .to_owned();
                            (p.clone(), name.clone(), name)
                        })
                        .collect();
                    self.modal = Some(ModalState::BulkRename {
                        items,
                        focus_requested: true,
                    });
                } else if let Some(entry) = self.workspace.panes[pane_id].hovered_entry().cloned() {
                    self.modal = Some(ModalState::Rename {
                        from: entry.path,
                        orig_name: entry.name.clone(),
                        is_dir: entry.dir,
                        input: entry.name,
                        focus_requested: true,
                    });
                }
            }
            ActionId::Trash => {
                // Instant Trash without confirmation; undoable with Cmd+Z.
                self.workspace.panes[pane_id].visual_anchor = None;
                let count = self.workspace.affected_targets(pane_id).len();
                if count > 0 {
                    let action = self.resolve_trash_action();
                    self.tasks
                        .record(format!("Trash {count} item(s)"), TaskStatus::Done, None);
                    self.dispatch_pane(pane_id, action, HistoryOp::None, ctx);
                }
            }
            ActionId::DeletePermanent => {
                self.workspace.panes[pane_id].visual_anchor = None;
                let targets = self.workspace.affected_targets(pane_id);
                if !targets.is_empty() {
                    self.modal = Some(ModalState::DeletePermanent { targets });
                }
            }
            ActionId::Undo => self.perform_undo(ctx),
            ActionId::CopyPath => {
                if let Some(entry) = self.workspace.panes[pane_id].hovered_entry() {
                    ctx.copy_text(entry.path.clone());
                    self.show_toast("Copied path", false);
                }
            }
            ActionId::CopyDir => {
                if let Some(snap) = &self.workspace.panes[pane_id].snapshot {
                    ctx.copy_text(snap.cwd.clone());
                    self.show_toast("Copied parent directory", false);
                }
            }
            ActionId::CopyName => {
                if let Some(entry) = self.workspace.panes[pane_id].hovered_entry() {
                    ctx.copy_text(entry.name.clone());
                    self.show_toast("Copied filename", false);
                }
            }
            ActionId::CopyNameNoExt => {
                if let Some(entry) = self.workspace.panes[pane_id].hovered_entry() {
                    let stem = if entry.dir {
                        entry.name.as_str()
                    } else {
                        Path::new(&entry.name)
                            .file_stem()
                            .and_then(|s| s.to_str())
                            .unwrap_or(entry.name.as_str())
                    };
                    ctx.copy_text(stem.to_owned());
                    self.show_toast("Copied name without extension", false);
                }
            }
            ActionId::CopyToOtherPane => self.copy_to_other_pane(false, ctx),
            _ => unreachable!("handled by domain router"),
        }
    }

    fn exec_search_sort_action(
        &mut self,
        pane_id: usize,
        action_id: ActionId,
        ctx: &egui::Context,
    ) {
        match action_id {
            ActionId::ToggleHidden => {
                self.dispatch_pane(
                    pane_id,
                    Action::Hidden {
                        mode: Some("toggle".into()),
                    },
                    HistoryOp::None,
                    ctx,
                );
            }
            ActionId::FindNext => self.open_find_modal(false),
            ActionId::FindPrev => self.open_find_modal(true),
            ActionId::FindNextMatch => {
                let q = self.nav_input.last_find_query.clone();
                let prev = self.nav_input.last_find_prev;
                self.jump_to_find_match(&q, prev, true, ctx);
            }
            ActionId::FindPrevMatch => {
                let q = self.nav_input.last_find_query.clone();
                let prev = !self.nav_input.last_find_prev;
                self.jump_to_find_match(&q, prev, true, ctx);
            }
            ActionId::Filter => {
                self.nav_input.request_filter_focus = true;
            }
            ActionId::Search => self.open_search_modal(SearchMode::Name),
            ActionId::SearchContent => self.open_search_modal(SearchMode::Content),
            ActionId::Zoxide => {
                self.modal = Some(ModalState::Zoxide {
                    filter: String::new(),
                    entries: Vec::new(),
                    loading: true,
                    error: None,
                    selected_idx: 0,
                    focus_requested: true,
                });
                let tx = self.tx.clone();
                let ctx_clone = ctx.clone();
                self.runtime.spawn(async move {
                    let res = query_zoxide().await.map_err(|e| format!("{e:#}"));
                    let _ = tx.send(AppEvent::ZoxideLoaded { result: res });
                    ctx_clone.request_repaint();
                });
            }
            ActionId::Fzf => {
                let Some(snap) = &self.workspace.panes[pane_id].snapshot else {
                    return;
                };
                let dir = snap.cwd.clone();
                let show_hidden = snap.pref.show_hidden;
                let sort_dir_first = snap.pref.sort_dir_first;
                self.modal = Some(ModalState::Fzf {
                    query: String::new(),
                    entries: Vec::new(),
                    loading: true,
                    error: None,
                    selected_idx: 0,
                    focus_requested: true,
                });
                let tx = self.tx.clone();
                let ctx_clone = ctx.clone();
                self.runtime.spawn(async move {
                    let res = list_fzf_candidates(&dir, show_hidden, sort_dir_first)
                        .await
                        .map_err(|e| format!("{e:#}"));
                    let _ = tx.send(AppEvent::FzfLoaded { result: res });
                    ctx_clone.request_repaint();
                });
            }
            ActionId::SortMtime => self.apply_sort("mtime", false, ctx),
            ActionId::SortMtimeRev => self.apply_sort("mtime", true, ctx),
            ActionId::SortBtime => self.apply_sort("btime", false, ctx),
            ActionId::SortBtimeRev => self.apply_sort("btime", true, ctx),
            ActionId::SortExt => self.apply_sort("extension", false, ctx),
            ActionId::SortExtRev => self.apply_sort("extension", true, ctx),
            ActionId::SortAlpha => self.apply_sort("alphabetical", false, ctx),
            ActionId::SortAlphaRev => self.apply_sort("alphabetical", true, ctx),
            ActionId::SortNatural => self.apply_sort("natural", false, ctx),
            ActionId::SortNaturalRev => self.apply_sort("natural", true, ctx),
            ActionId::SortSize => self.apply_sort("size", false, ctx),
            ActionId::SortSizeRev => self.apply_sort("size", true, ctx),
            ActionId::LinemodeSize => self.set_linemode("size", ctx),
            ActionId::LinemodePerms => self.set_linemode("permissions", ctx),
            ActionId::LinemodeBtime => self.set_linemode("btime", ctx),
            ActionId::LinemodeMtime => self.set_linemode("mtime", ctx),
            ActionId::LinemodeOwner => self.set_linemode("owner", ctx),
            ActionId::LinemodeNone => self.set_linemode("none", ctx),
            _ => unreachable!("handled by domain router"),
        }
    }

    fn exec_tab_pane_action(&mut self, pane_id: usize, action_id: ActionId, ctx: &egui::Context) {
        match action_id {
            ActionId::TabNew => {
                self.dispatch_pane(
                    pane_id,
                    Action::TabCreate { path: None },
                    HistoryOp::None,
                    ctx,
                );
            }
            ActionId::TabClose => {
                let tabs_len = self.workspace.panes[pane_id]
                    .snapshot
                    .as_ref()
                    .map_or(0, |s| s.tabs.len());
                if tabs_len > 1 {
                    let idx = self.workspace.panes[pane_id].tab_index;
                    self.close_tab(pane_id, idx, ctx);
                }
            }
            ActionId::TabPrev => self.step_tab(pane_id, -1, ctx),
            ActionId::TabNext => self.step_tab(pane_id, 1, ctx),
            ActionId::SplitToggle => self.toggle_split(ctx),
            ActionId::SplitOrientation => self.toggle_split_orientation(ctx),
            ActionId::SplitFocus => {
                if self.workspace.split_mode != SplitMode::Single {
                    let next = self.workspace.inactive_pane_idx();
                    self.focus_pane(next, ctx);
                }
            }
            ActionId::TogglePreview => {
                self.preview.show_preview = !self.preview.show_preview;
                if self.preview.show_preview {
                    self.schedule_shared_preview(0, ctx);
                } else {
                    self.preview.seq += 1;
                    self.preview
                        .latest_seq
                        .store(self.preview.seq, Ordering::Relaxed);
                    self.preview.state = PreviewState::Idle;
                }
            }
            _ => unreachable!("handled by domain router"),
        }
    }

    fn exec_system_action(&mut self, pane_id: usize, action_id: ActionId, ctx: &egui::Context) {
        match action_id {
            ActionId::Refresh => {
                self.preview.cache.clear();
                self.preview.state = PreviewState::Idle;
                self.dispatch_pane(pane_id, Action::Refresh, HistoryOp::None, ctx);
            }
            ActionId::ShellBg => self.open_shell_modal(false),
            ActionId::ShellInteractive => self.open_shell_modal(true),
            ActionId::Spot => {
                if let Some(entry) = self.workspace.panes[pane_id].hovered_entry().cloned() {
                    self.open_spot_modal(&entry, ctx);
                }
            }
            ActionId::TasksShow => {
                self.modal = Some(ModalState::Tasks);
            }
            ActionId::Escape => {
                if self.workspace.panes[pane_id]
                    .visual_anchor
                    .take()
                    .is_some()
                {
                    self.show_toast("Exited VISUAL mode", false);
                } else if !self.workspace.panes[pane_id].filter.is_empty() {
                    self.workspace.panes[pane_id].filter.clear();
                } else if self.workspace.panes[pane_id]
                    .snapshot
                    .as_ref()
                    .is_some_and(|s| !s.selected.is_empty())
                {
                    self.dispatch_pane(pane_id, Action::ClearSelect, HistoryOp::None, ctx);
                } else if self.workspace.panes[pane_id]
                    .snapshot
                    .as_ref()
                    .is_some_and(|s| !s.yanked.paths.is_empty())
                {
                    self.dispatch_pane(pane_id, Action::Unyank, HistoryOp::None, ctx);
                }
            }
            ActionId::Help => {
                self.modal = Some(ModalState::Settings {
                    tab: SettingsTab::General,
                    filter: String::new(),
                    capturing: None,
                    recorded: Vec::new(),
                    editor: None,
                    plugin_args: String::new(),
                    write_to_yazi: false,
                    custom_rule: CustomRuleDraft::default(),
                });
            }
            ActionId::Quit => self.quit_app(true, ctx),
            ActionId::QuitNoCwd => self.quit_app(false, ctx),
            _ => unreachable!("handled by domain router"),
        }
    }

    fn open_find_modal(&mut self, previous: bool) {
        self.modal = Some(ModalState::Find {
            query: self.nav_input.last_find_query.clone(),
            previous,
            focus_requested: true,
        });
    }

    fn open_search_modal(&mut self, mode: SearchMode) {
        self.modal = Some(ModalState::Search {
            query: String::new(),
            mode,
            searching: false,
            results: Vec::new(),
            error: None,
            seq: 0,
            focus_requested: true,
        });
    }

    fn open_shell_modal(&mut self, interactive: bool) {
        self.modal = Some(ModalState::Shell {
            cmd: String::new(),
            interactive,
            running: false,
            exit_code: None,
            output: None,
            focus_requested: true,
        });
    }

    fn step_tab(&mut self, pane_id: usize, delta: isize, ctx: &egui::Context) {
        let tabs_len = self.workspace.panes[pane_id]
            .snapshot
            .as_ref()
            .map_or(0, |s| s.tabs.len());
        if tabs_len > 1 {
            let cur = self.workspace.panes[pane_id].tab_index as isize;
            let next = (cur + delta).rem_euclid(tabs_len as isize) as usize;
            self.workspace.panes[pane_id].tab_index = next;
            self.dispatch_pane(
                pane_id,
                Action::TabSwitch { index: next },
                HistoryOp::None,
                ctx,
            );
        }
    }
}
