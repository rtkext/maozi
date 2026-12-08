use crate::{
    fs_ops::{create_entry_on_disk, rename_entry_on_disk},
    protocol::{Action, PluginBridgeOutput, PluginNotice, Snapshot},
    undo::{UndoEntry, UndoStack, snapshot_dir_entries},
};
use anyhow::{Context, Result, bail, ensure};
use glaza_platform::{
    TrashBeforeSnapshot, archive::extract_archive, fs_meta::file_identity, map_dir_identities,
    match_trashed_items, restore_trashed_item, snapshot_trash_before,
};
use glaza_yazi_config::{SUPPORTED_SORT_KEYS, split_command_args};
use std::{
    collections::{HashMap, HashSet},
    fs,
    path::{Path, PathBuf},
    process::Stdio,
    sync::atomic::{AtomicU64, Ordering},
    time::{Duration, Instant},
};
use tokio::{process::Command, time};

const SNAPSHOT: &str = include_str!("snapshot.lua");
static BRIDGE_REQ_SEQ: AtomicU64 = AtomicU64::new(1);

/// Parameters for invoking a Yazi previewer (`mode = "peek"`) or spotter (`mode = "spot"`) plugin.
pub struct PluginBridgeRequest<'a> {
    pub mode: &'a str,
    pub plugin_run: &'a str,
    pub path: &'a str,
    pub mime: Option<&'a str>,
    pub cols: u16,
    pub rows: u16,
    pub skip: usize,
}

/// Async client for querying state and dispatching actions to a running Yazi [`Session`](crate::Session).
#[derive(Clone)]
pub struct Client {
    ya: PathBuf,
    runtime: PathBuf,
    id: String,
    undo_stack: UndoStack,
}

impl Client {
    pub(crate) fn new(ya: PathBuf, runtime: PathBuf, id: String) -> Self {
        Self {
            ya,
            runtime,
            id,
            undo_stack: UndoStack::new(),
        }
    }

    async fn exec(&self, args: &[&str]) -> Result<Vec<u8>> {
        let output = time::timeout(
            Duration::from_secs(4),
            Command::new(&self.ya)
                .env("XDG_RUNTIME_DIR", &self.runtime)
                .env("YAZI_ID", &self.id)
                .env("YAZI_PID", &self.id)
                .stdin(Stdio::null())
                .kill_on_drop(true)
                .arg("exec")
                .args(args)
                .output(),
        )
        .await
        .context("Yazi did not respond")??;
        ensure!(
            output.status.success(),
            "ya {}: {}",
            args.first().copied().unwrap_or(""),
            String::from_utf8_lossy(&output.stderr).trim(),
        );
        Ok(output.stdout)
    }

    /// Polls Yazi until the active folder finishes loading and returns its [`Snapshot`].
    pub async fn snapshot(&self) -> Result<Snapshot> {
        let deadline = Instant::now() + Duration::from_secs(4);
        loop {
            match self.exec(&["lua", SNAPSHOT]).await {
                Ok(data) => {
                    let mut snapshot: Snapshot = serde_json::from_slice(&data)
                        .context("Invalid directory snapshot from Yazi")?;
                    if let Some(error) = &snapshot.error {
                        bail!("{}: {error}", snapshot.cwd);
                    }
                    if snapshot.loaded {
                        snapshot.can_undo = self.undo_stack.has_undo();
                        return Ok(snapshot);
                    }
                    ensure!(
                        Instant::now() < deadline,
                        "Yazi is still loading {}",
                        snapshot.cwd
                    );
                }
                Err(error) if Instant::now() >= deadline => return Err(error),
                Err(_) => {}
            }
            time::sleep(Duration::from_millis(45)).await;
        }
    }

    /// Optionally navigates to `target` directory and returns the resulting [`Snapshot`].
    pub async fn browse(&self, target: Option<&str>) -> Result<Snapshot> {
        if let Some(target) = target {
            let path = Path::new(target);
            ensure!(
                path.is_absolute() && path.is_dir(),
                "Not a local directory: {target}"
            );
            self.exec(&["cd", "--raw", target]).await?;
        }
        self.snapshot().await
    }

    /// Executes an [`Action`] against the Yazi session and returns the updated [`Snapshot`].
    pub async fn dispatch(&self, action: Action) -> Result<Snapshot> {
        let mut notice: Option<String> = None;
        let mut carried_notices: Vec<PluginNotice> = Vec::new();

        match action {
            Action::Cd { path } => {
                let target = Path::new(&path);
                ensure!(
                    target.is_absolute() && target.is_dir(),
                    "Not a local directory: {path}"
                );
                self.exec(&["cd", "--raw", &path]).await?;
            }
            Action::Enter => {
                self.exec(&["enter"]).await?;
            }
            Action::Leave => {
                self.exec(&["leave"]).await?;
            }
            Action::Refresh => {
                self.exec(&["refresh"]).await?;
            }
            Action::Arrow { delta } => {
                let d = delta.to_string();
                self.exec(&["arrow", &d]).await?;
            }
            Action::HoverIndex { index } => {
                let current = self.snapshot().await?;
                if !current.files.is_empty() {
                    let clamped = index.min(current.files.len() - 1);
                    let delta = clamped as isize - current.cursor as isize;
                    if delta != 0 {
                        let d = delta.to_string();
                        self.exec(&["arrow", &d]).await?;
                    }
                }
            }
            Action::Top => {
                self.exec(&["arrow", "-99999999"]).await?;
            }
            Action::Bottom => {
                self.exec(&["arrow", "99999999"]).await?;
            }
            Action::Hidden { mode } => {
                let m = mode.as_deref().unwrap_or("toggle");
                ensure!(
                    matches!(m, "toggle" | "show" | "hide"),
                    "Invalid hidden mode: {m}"
                );
                self.exec(&["hidden", m]).await?;
            }
            Action::Sort {
                by,
                reverse,
                dir_first,
            } => {
                ensure!(
                    SUPPORTED_SORT_KEYS.contains(&by.as_str()),
                    "Unsupported sort key: {by}"
                );
                let rev = if reverse { "--reverse=yes" } else { "--reverse=no" };
                let df = if dir_first {
                    "--dir-first=yes"
                } else {
                    "--dir-first=no"
                };
                self.exec(&["sort", &by, rev, df]).await?;
            }
            Action::Linemode { mode } => {
                ensure!(
                    matches!(
                        mode.as_str(),
                        "none" | "size" | "btime" | "mtime" | "permissions" | "owner"
                    ),
                    "Unsupported linemode: {mode}"
                );
                self.exec(&["linemode", &mode]).await?;
            }
            Action::Toggle { state } => {
                match state.as_deref() {
                    Some("on") => self.exec(&["toggle", "--state=on"]).await?,
                    Some("off") => self.exec(&["toggle", "--state=off"]).await?,
                    None => self.exec(&["toggle"]).await?,
                    Some(other) => bail!("Invalid toggle state: {other}"),
                };
            }
            Action::ToggleAll { state } => {
                match state.as_deref() {
                    Some("on") => self.exec(&["toggle_all", "--state=on"]).await?,
                    Some("off") => self.exec(&["toggle_all", "--state=off"]).await?,
                    None => self.exec(&["toggle_all"]).await?,
                    Some(other) => bail!("Invalid toggle_all state: {other}"),
                };
            }
            Action::ClearSelect => {
                self.exec(&["escape", "--select"]).await?;
            }
            Action::Yank { cut, paths } => {
                if !paths.is_empty() {
                    let snap = self.snapshot().await?;
                    let single_hovered = paths.len() == 1
                        && snap.selected.is_empty()
                        && snap.hovered.as_deref() == Some(paths[0].as_str());
                    if !single_hovered {
                        self.sync_selection_with_snap(&snap, &paths).await?;
                    }
                }
                if cut {
                    self.exec(&["yank", "--cut"]).await?;
                } else {
                    self.exec(&["yank"]).await?;
                }
            }
            Action::Unyank => {
                self.exec(&["unyank"]).await?;
            }
            Action::Paste { force } => {
                notice = self.paste_and_record(force).await?;
            }
            Action::Remove { permanently } => {
                (notice, carried_notices) = self.remove_and_sync(permanently).await?;
            }
            Action::TabCreate { path } => {
                self.exec(&["tab_create", "--current"]).await?;
                if let Some(p) = path {
                    let target = Path::new(&p);
                    ensure!(
                        target.is_absolute() && target.is_dir(),
                        "Not a local directory: {p}"
                    );
                    self.exec(&["cd", "--raw", &p]).await?;
                }
            }
            Action::TabSwitch { index } => {
                let idx = index.to_string();
                self.exec(&["tab_switch", &idx]).await?;
            }
            Action::TabClose { index } => {
                let idx = index.to_string();
                self.exec(&["tab_close", &idx]).await?;
            }
            Action::Create { name } => {
                let snap = self.snapshot().await?;
                let cwd = PathBuf::from(&snap.cwd);
                let created = create_entry_on_disk(&cwd, &name)?;
                self.undo_stack.push(UndoEntry::TrashPaths {
                    paths: vec![created.clone()],
                    cwd,
                    label: format!("Removed {}", name.trim()),
                });
                self.exec(&["refresh"]).await?;
                self.hover_path(&created).await?;
                notice = Some(format!("Created {}", name.trim()));
            }
            Action::Rename { from, to_name } => {
                let snap = self.snapshot().await?;
                let from_path = PathBuf::from(&from);
                let renamed = rename_entry_on_disk(&from_path, &to_name)?;
                if renamed != from_path {
                    self.undo_stack.push(UndoEntry::RenameBack {
                        from: renamed.clone(),
                        to: from_path,
                        cwd: PathBuf::from(&snap.cwd),
                        label: format!("Reverted rename to {to_name}"),
                    });
                }
                self.exec(&["refresh"]).await?;
                self.hover_path(&renamed).await?;
                notice = Some(format!("Renamed to {to_name}"));
            }
            Action::BulkRename { pairs } => {
                let snap = self.snapshot().await?;
                let mut reverted = Vec::new();
                let mut last_target = None;
                for (from, to_name) in pairs {
                    let from_path = PathBuf::from(&from);
                    let renamed = rename_entry_on_disk(&from_path, &to_name)?;
                    if renamed != from_path {
                        reverted.push((renamed.clone(), from_path));
                        last_target = Some(renamed);
                    }
                }
                if !reverted.is_empty() {
                    let count = reverted.len();
                    reverted.reverse();
                    self.undo_stack.push(UndoEntry::RenameBatchBack {
                        pairs: reverted,
                        cwd: PathBuf::from(&snap.cwd),
                        label: format!("Reverted bulk rename ({count})"),
                    });
                    self.exec(&["refresh"]).await?;
                    if let Some(target) = last_target {
                        let _ = self.hover_path(&target).await;
                    }
                    notice = Some(format!("Renamed {count} item(s)"));
                }
            }
            Action::SelectPaths { paths } => {
                let snap = self.snapshot().await?;
                self.sync_selection_with_snap(&snap, &paths).await?;
            }
            Action::Plugin { name, args } => {
                ensure!(!name.trim().is_empty(), "Empty Yazi plugin name");
                if name == "native-trash" {
                    (notice, carried_notices) = self.native_trash_and_sync(&args).await?;
                } else {
                    self.invoke_plugin_raw(&name, &args).await?;
                }
            }
            Action::LuaCommand { name, args } => {
                ensure!(!name.trim().is_empty(), "Empty Lua command name");
                let encoded_args = args
                    .iter()
                    .map(|a| lua_quote(a))
                    .collect::<Vec<_>>()
                    .join(", ");
                let script = format!(
                    "if not _G.glaza then return {{ ok = false, error = 'glaza Lua API unavailable' }} end\n\
                     local ok, res = _G.glaza.run_command({}, {{ {encoded_args} }})\n\
                     return {{ ok = ok, message = (ok and type(res) == 'string' and res ~= '') and res or nil, error = (not ok) and tostring(res) or nil }}",
                    lua_quote(&name)
                );
                let raw = self.exec(&["lua", &script]).await?;
                #[derive(serde::Deserialize)]
                struct LuaCmdResp {
                    #[serde(default)]
                    ok: bool,
                    #[serde(default)]
                    message: Option<String>,
                    #[serde(default)]
                    error: Option<String>,
                }
                if let Ok(resp) = serde_json::from_slice::<LuaCmdResp>(&raw) {
                    ensure!(
                        resp.ok,
                        "{}",
                        resp.error
                            .unwrap_or_else(|| format!("Lua command '{name}' failed"))
                    );
                    if let Some(msg) = resp.message {
                        notice = Some(msg);
                    }
                }
            }
            Action::YaziExec { args } => {
                ensure!(!args.is_empty(), "Empty Yazi command");
                if args.first().is_some_and(|cmd| cmd == "plugin") && args.len() >= 2 {
                    self.invoke_plugin_raw(&args[1], &args[2..]).await?;
                } else {
                    let refs: Vec<&str> = args.iter().map(String::as_str).collect();
                    self.exec(&refs).await?;
                }
            }
            Action::Extract { path } => {
                let archive_path = PathBuf::from(&path);
                let extracted = extract_archive(&archive_path)?;
                let parent = archive_path
                    .parent()
                    .unwrap_or_else(|| Path::new("/"))
                    .to_path_buf();
                let ext_name = extracted
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("extracted")
                    .to_owned();
                self.undo_stack.push(UndoEntry::TrashPaths {
                    paths: vec![extracted.clone()],
                    cwd: parent,
                    label: format!("Removed extracted {ext_name}"),
                });
                self.exec(&["refresh"]).await?;
                self.hover_path(&extracted).await?;
                notice = Some(format!("Extracted -> {ext_name}"));
            }
            Action::Undo => {
                notice = self.perform_undo().await?;
            }
        }

        let mut snap = self.snapshot().await?;
        if !carried_notices.is_empty() {
            carried_notices.extend(snap.plugin_notices);
            snap.plugin_notices = carried_notices;
        }
        snap.notice = notice;
        Ok(snap)
    }

    /// Navigates to the parent of `target` (or `target` itself if root) and hovers `target`.
    pub async fn reveal(&self, target: &Path) -> Result<Snapshot> {
        ensure!(target.is_absolute(), "Path must be absolute: {}", target.display());
        if target.is_dir() {
            if let Some(parent_dir) = target.parent() {
                self.exec(&["cd", "--raw", &parent_dir.to_string_lossy()]).await?;
                self.hover_path(target).await?;
            } else {
                self.exec(&["cd", "--raw", &target.to_string_lossy()]).await?;
            }
        } else {
            let parent_dir = target
                .parent()
                .context("Target file has no parent directory")?;
            self.exec(&["cd", "--raw", &parent_dir.to_string_lossy()]).await?;
            self.hover_path(target).await?;
        }
        self.snapshot().await
    }

    async fn invoke_plugin_raw(&self, name: &str, args: &[String]) -> Result<()> {
        let mut rest = args;
        let mut sync_mode = false;
        while let Some(first) = rest.first() {
            if first == "--" {
                rest = &rest[1..];
                break;
            }
            if first == "--sync" {
                sync_mode = true;
                rest = &rest[1..];
                continue;
            }
            break;
        }
        // Always emit via `ya.emit('plugin', ...)` rather than `ya exec plugin <name>` because
        // Yazi's built-in `dds` plugin fails to format empty/nil async plugin returns in `pub_to`,
        // leaving `ya exec` hanging until the RPC timeout (`Yazi did not respond: deadline has elapsed`).
        let mut fields = vec![lua_quote(name)];
        if sync_mode {
            fields.push("sync = true".to_owned());
        }
        for arg in rest {
            fields.push(lua_quote(arg));
        }
        let script = format!("ya.emit('plugin', {{ {} }})", fields.join(", "));
        self.exec(&["lua", &script]).await?;
        Ok(())
    }

    async fn native_trash_and_sync(
        &self,
        args: &[String],
    ) -> Result<(Option<String>, Vec<PluginNotice>)> {
        let Some((before, target_strs, before_inodes, trash_before)) =
            self.prepare_removal(false).await?
        else {
            return Ok((None, Vec::new()));
        };
        let target_set: HashSet<String> = target_strs.iter().cloned().collect();
        self.invoke_plugin_raw("native-trash", args).await?;
        self.finish_removal(before, target_strs, &target_set, &before_inodes, &trash_before, false)
            .await
    }

    async fn remove_and_sync(
        &self,
        permanently: bool,
    ) -> Result<(Option<String>, Vec<PluginNotice>)> {
        let Some((before, target_strs, before_inodes, trash_before)) =
            self.prepare_removal(permanently).await?
        else {
            return Ok((None, Vec::new()));
        };
        let target_set: HashSet<String> = target_strs.iter().cloned().collect();

        if permanently {
            self.exec(&["remove", "--permanently", "--force"]).await?;
        } else {
            self.exec(&["remove", "--force"]).await?;
        }

        self.finish_removal(
            before,
            target_strs,
            &target_set,
            &before_inodes,
            &trash_before,
            permanently,
        )
        .await
    }

    async fn prepare_removal(
        &self,
        permanently: bool,
    ) -> Result<
        Option<(
            Snapshot,
            Vec<String>,
            Vec<(PathBuf, Option<(u64, u64)>)>,
            TrashBeforeSnapshot,
        )>,
    > {
        let before = self.snapshot().await?;
        let target_strs: Vec<String> = if !before.selected.is_empty() {
            before.selected.clone()
        } else if let Some(h) = &before.hovered {
            vec![h.clone()]
        } else {
            return Ok(None);
        };

        let before_inodes: Vec<(PathBuf, Option<(u64, u64)>)> = target_strs
            .iter()
            .map(|p| {
                let pb = PathBuf::from(p);
                let id = file_identity(&pb);
                (pb, id)
            })
            .collect();

        let trash_before = if !permanently {
            snapshot_trash_before()
        } else {
            TrashBeforeSnapshot::default()
        };
        Ok(Some((before, target_strs, before_inodes, trash_before)))
    }

    async fn finish_removal(
        &self,
        before: Snapshot,
        target_strs: Vec<String>,
        target_set: &HashSet<String>,
        before_inodes: &[(PathBuf, Option<(u64, u64)>)],
        trash_before: &TrashBeforeSnapshot,
        permanently: bool,
    ) -> Result<(Option<String>, Vec<PluginNotice>)> {
        // Wait until the trash/remove task completes and updates folder.files so the cursor
        // lands on the next live file instead of pointing at a deleted entry.
        let deadline = Instant::now() + Duration::from_secs(3);
        let mut last_refresh = Instant::now();
        let mut drained_notices: Vec<PluginNotice> = Vec::new();
        let settled = loop {
            let mut snap = self.snapshot().await?;
            if !snap.plugin_notices.is_empty() {
                drained_notices.append(&mut snap.plugin_notices);
            }
            if drained_notices.iter().any(|n| n.level == "error") {
                break snap;
            }
            let removed_from_view = snap.cwd != before.cwd
                || !snap.files.iter().any(|f| target_set.contains(&f.path));
            let removed_from_disk = target_strs
                .iter()
                .all(|p| Path::new(p).symlink_metadata().is_err());
            let hovered_alive = snap
                .hovered
                .as_ref()
                .is_none_or(|h| Path::new(h).symlink_metadata().is_ok());

            if removed_from_view && removed_from_disk && hovered_alive {
                break snap;
            }
            if Instant::now() >= deadline {
                let _ = self.exec(&["refresh"]).await;
                break self.snapshot().await?;
            }
            if last_refresh.elapsed() >= Duration::from_millis(120) {
                let _ = self.exec(&["refresh"]).await;
                last_refresh = Instant::now();
            }
            time::sleep(Duration::from_millis(30)).await;
        };

        // Keep cursor on the next file (same index, clamped to new length) if Yazi reset to 0.
        if settled.cwd == before.cwd && !settled.files.is_empty() {
            let desired_idx = before.cursor.min(settled.files.len() - 1);
            let desired_path = settled.files[desired_idx].path.clone();
            if settled.hovered.as_deref() != Some(desired_path.as_str())
                && settled.cursor == 0
                && desired_idx > 0
            {
                let d = (desired_idx as isize - settled.cursor as isize).to_string();
                let _ = self.exec(&["arrow", &d]).await;
            }
        }

        if !permanently {
            let restored_pairs = match_trashed_items(before_inodes, trash_before);
            if !restored_pairs.is_empty() {
                let count = restored_pairs.len();
                self.undo_stack.push(UndoEntry::RestoreFromTrash {
                    items: restored_pairs,
                    cwd: PathBuf::from(&before.cwd),
                    label: format!("Restored {count} item(s) from Trash"),
                });
            }
            let still_present = target_strs
                .iter()
                .all(|p| Path::new(p).symlink_metadata().is_ok());
            if still_present {
                return Ok((None, drained_notices));
            }
            return Ok((
                Some(format!(
                    "Moved {} item(s) to Trash (Cmd+Z to undo)",
                    target_strs.len()
                )),
                drained_notices,
            ));
        }

        Ok((
            Some(format!("Deleted {} item(s)", target_strs.len())),
            drained_notices,
        ))
    }

    async fn paste_and_record(&self, force: bool) -> Result<Option<String>> {
        let before = self.snapshot().await?;
        let yanked = before.yanked.paths.clone();
        if yanked.is_empty() {
            return Ok(Some("Nothing yanked to paste".to_owned()));
        }

        let dest_dir = PathBuf::from(&before.cwd);
        let is_cut = before.yanked.is_cut;
        let existing_before = snapshot_dir_entries(&dest_dir);
        let source_info: Vec<(PathBuf, Option<(u64, u64)>)> = yanked
            .iter()
            .map(|p| {
                let pb = PathBuf::from(p);
                let id = file_identity(&pb);
                (pb, id)
            })
            .collect();

        if force {
            self.exec(&["paste", "--force"]).await?;
        } else {
            self.exec(&["paste"]).await?;
        }

        // Wait until Yazi finishes copying/moving and updates the directory listing.
        let deadline = Instant::now() + Duration::from_secs(4);
        let mut last_refresh = Instant::now();
        let new_paths = loop {
            let existing_now = snapshot_dir_entries(&dest_dir);
            let created_now = existing_now
                .difference(&existing_before)
                .cloned()
                .collect::<Vec<_>>();
            let sources_gone = !is_cut
                || source_info
                    .iter()
                    .all(|(p, _)| p.parent() == Some(dest_dir.as_path()) || !p.exists());

            if (!created_now.is_empty() || force) && sources_gone {
                let _ = self.exec(&["refresh"]).await;
                break created_now;
            }
            if Instant::now() >= deadline {
                let _ = self.exec(&["refresh"]).await;
                break created_now;
            }
            if last_refresh.elapsed() >= Duration::from_millis(120) {
                let _ = self.exec(&["refresh"]).await;
                last_refresh = Instant::now();
            }
            time::sleep(Duration::from_millis(35)).await;
        };

        if is_cut {
            let mut moves = Vec::new();
            let dir_by_ino = map_dir_identities(&dest_dir);
            for (src, opt_id) in &source_info {
                if let Some(id) = opt_id
                    && let Some(dest) = dir_by_ino.get(id)
                    && dest != src
                {
                    moves.push((dest.clone(), src.clone()));
                    continue;
                }
                if let Some(name) = src.file_name() {
                    let candidate = dest_dir.join(name);
                    if candidate.exists() && &candidate != src && !src.exists() {
                        moves.push((candidate, src.clone()));
                    }
                }
            }
            if !moves.is_empty() {
                let count = moves.len();
                self.undo_stack.push(UndoEntry::MoveBack {
                    moves,
                    cwd: dest_dir,
                    label: format!("Moved {count} item(s) back"),
                });
            }
        } else if !new_paths.is_empty() {
            let count = new_paths.len();
            self.undo_stack.push(UndoEntry::TrashPaths {
                paths: new_paths,
                cwd: dest_dir,
                label: format!("Undid paste of {count} item(s)"),
            });
        }

        Ok(Some(format!("Pasted {} item(s)", yanked.len())))
    }

    async fn perform_undo(&self) -> Result<Option<String>> {
        let Some(entry) = self.undo_stack.pop() else {
            return Ok(Some("Nothing to undo".to_owned()));
        };

        let result: Result<(PathBuf, Option<PathBuf>, String)> = async {
            match entry.clone() {
                UndoEntry::RestoreFromTrash { items, cwd, label } => {
                    for item in &items {
                        ensure!(
                            item.trashed_path.symlink_metadata().is_ok(),
                            "Trashed item no longer exists: {}",
                            item.trashed_path.display()
                        );
                        ensure!(
                            item.original_path.symlink_metadata().is_err(),
                            "Cannot restore, path already exists: {}",
                            item.original_path.display()
                        );
                    }
                    let mut first_restored = None;
                    for item in items {
                        restore_trashed_item(&item)?;
                        if first_restored.is_none() {
                            first_restored = Some(item.original_path);
                        }
                    }
                    Ok((cwd, first_restored, label))
                }
                UndoEntry::RenameBack { from, to, cwd, label } => {
                    ensure!(from.exists(), "Item no longer exists: {}", from.display());
                    ensure!(!to.exists(), "Cannot revert rename, target exists: {}", to.display());
                    fs::rename(&from, &to)?;
                    Ok((cwd, Some(to), label))
                }
                UndoEntry::RenameBatchBack { pairs, cwd, label } => {
                    let mut first = None;
                    for (from, to) in &pairs {
                        ensure!(from.exists(), "Item no longer exists: {}", from.display());
                        ensure!(!to.exists(), "Cannot revert rename, target exists: {}", to.display());
                    }
                    for (from, to) in pairs {
                        fs::rename(&from, &to)?;
                        if first.is_none() {
                            first = Some(to);
                        }
                    }
                    Ok((cwd, first, label))
                }
                UndoEntry::MoveBack { moves, cwd, label } => {
                    for (cur, orig) in &moves {
                        ensure!(cur.exists(), "Moved item no longer exists: {}", cur.display());
                        ensure!(!orig.exists(), "Cannot move back, path exists: {}", orig.display());
                    }
                    let mut first = None;
                    for (cur, orig) in moves {
                        if let Some(parent) = orig.parent() {
                            fs::create_dir_all(parent)?;
                        }
                        fs::rename(&cur, &orig)?;
                        if first.is_none() {
                            first = Some(orig);
                        }
                    }
                    Ok((cwd, first, label))
                }
                UndoEntry::TrashPaths { paths, cwd, label } => {
                    let existing: Vec<PathBuf> = paths.into_iter().filter(|p| p.exists()).collect();
                    ensure!(!existing.is_empty(), "Nothing left to undo");
                    if cwd.is_dir() {
                        self.exec(&["cd", "--raw", &cwd.to_string_lossy()]).await?;
                        self.exec(&["refresh"]).await?;
                    }
                    let _ = self.exec(&["escape", "--select"]).await;
                    for p in &existing {
                        self.hover_path(p).await?;
                        self.exec(&["toggle", "--state=on"]).await?;
                    }
                    self.exec(&["remove", "--force"]).await?;
                    // Wait for Yazi to remove them from view.
                    let existing_set: HashSet<String> = existing
                        .iter()
                        .map(|p| p.to_string_lossy().into_owned())
                        .collect();
                    let deadline = Instant::now() + Duration::from_secs(2);
                    while Instant::now() < deadline {
                        let snap = self.snapshot().await?;
                        if !snap.files.iter().any(|f| existing_set.contains(&f.path)) {
                            break;
                        }
                        let _ = self.exec(&["refresh"]).await;
                        time::sleep(Duration::from_millis(35)).await;
                    }
                    Ok((cwd, None, label))
                }
            }
        }
        .await;

        match result {
            Ok((cwd, focus_target, label)) => {
                if cwd.is_dir() {
                    self.exec(&["cd", "--raw", &cwd.to_string_lossy()]).await?;
                }
                self.exec(&["refresh"]).await?;
                if let Some(target) = focus_target {
                    let _ = self.hover_path(&target).await;
                }
                Ok(Some(label))
            }
            Err(err) => {
                // Keep the undo entry if restoring failed (e.g. target already exists).
                self.undo_stack.push(entry);
                Err(err)
            }
        }
    }

    /// Runs a Yazi previewer (`mode = "peek"`) or spotter (`mode = "spot"`) plugin via `glaza-bridge.yazi`.
    pub async fn run_plugin_bridge(
        &self,
        req: PluginBridgeRequest<'_>,
    ) -> Result<PluginBridgeOutput> {
        let mut parts = split_command_args(req.plugin_run);
        ensure!(!parts.is_empty(), "Empty plugin command");
        let plugin_name = parts.remove(0);
        if parts.first().is_some_and(|s| s == "--") {
            parts.remove(0);
        }
        let req_id = BRIDGE_REQ_SEQ.fetch_add(1, Ordering::Relaxed).to_string();

        let encoded_args = parts
            .iter()
            .map(|a| lua_quote(a))
            .collect::<Vec<_>>()
            .join(", ");
        let mime_lua = req
            .mime
            .map(lua_quote)
            .unwrap_or_else(|| "nil".to_owned());
        let trigger_lua = format!(
            "local req = {{ mode = {}, plugin = {}, path = {}, req = {}, w = {}, h = {}, skip = {}, mime = {}, args = {{ {} }} }}\n\
             _G.__glaza_bridge_reqs = _G.__glaza_bridge_reqs or {{}}\n\
             _G.__glaza_bridge_reqs[{}] = req\n\
             _G.__glaza_bridge_queue = _G.__glaza_bridge_queue or {{}}\n\
             _G.__glaza_bridge_queue[#_G.__glaza_bridge_queue + 1] = req\n\
             ya.emit('plugin', {{ 'glaza-bridge' }})",
            lua_quote(req.mode),
            lua_quote(&plugin_name),
            lua_quote(req.path),
            lua_quote(&req_id),
            req.cols,
            req.rows,
            req.skip,
            mime_lua,
            encoded_args,
            lua_quote(&req_id),
        );
        self.exec(&["lua", &trigger_lua]).await?;

        let read_lua = format!(
            "local k = \"{req_id}\"; \
             local r = _G.__glaza_bridge_results and _G.__glaza_bridge_results[k] or nil; \
             if r then _G.__glaza_bridge_results[k] = nil end; \
             return r"
        );
        let deadline = Instant::now() + Duration::from_millis(1600);
        loop {
            if let Ok(bytes) = self.exec(&["lua", &read_lua]).await {
                let raw = String::from_utf8_lossy(&bytes);
                let trimmed = raw.trim();
                if !trimmed.is_empty() && trimmed != "null" {
                    let parsed: PluginBridgeOutput =
                        if let Ok(inner_json) = serde_json::from_str::<String>(trimmed) {
                            serde_json::from_str(&inner_json)
                        } else {
                            serde_json::from_str(trimmed)
                        }
                        .context("Invalid plugin bridge payload from Yazi")?;
                    return Ok(parsed);
                }
            }
            if Instant::now() >= deadline {
                bail!("Yazi plugin '{plugin_name}' timed out");
            }
            time::sleep(Duration::from_millis(30)).await;
        }
    }

    async fn sync_selection_with_snap(&self, snap: &Snapshot, paths: &[String]) -> Result<()> {
        let want: HashSet<&str> = paths.iter().map(String::as_str).collect();
        let current: HashSet<&str> = snap.selected.iter().map(String::as_str).collect();
        if want == current {
            return Ok(());
        }

        self.exec(&["escape", "--select"]).await?;
        if paths.is_empty() || snap.files.is_empty() {
            return Ok(());
        }

        let by_path: HashMap<&str, usize> = snap
            .files
            .iter()
            .enumerate()
            .map(|(i, e)| (e.path.as_str(), i))
            .collect();
        let mut indices: Vec<usize> = paths
            .iter()
            .filter_map(|p| by_path.get(p.as_str()).copied())
            .collect();
        indices.sort_unstable();
        indices.dedup();

        let mut cur_idx = snap.cursor.min(snap.files.len() - 1);
        for target_idx in indices {
            let delta = target_idx as isize - cur_idx as isize;
            if delta != 0 {
                let d = delta.to_string();
                self.exec(&["arrow", &d]).await?;
                cur_idx = target_idx;
            }
            self.exec(&["toggle", "--state=on"]).await?;
        }

        let restore_delta = snap.cursor.min(snap.files.len() - 1) as isize - cur_idx as isize;
        if restore_delta != 0 {
            let d = restore_delta.to_string();
            let _ = self.exec(&["arrow", &d]).await;
        }
        Ok(())
    }

    async fn hover_path(&self, target: &Path) -> Result<()> {
        let target_str = target.to_string_lossy();
        let snap = self.snapshot().await?;
        if let Some(idx) = snap.files.iter().position(|e| e.path == target_str) {
            let delta = idx as isize - snap.cursor as isize;
            if delta != 0 {
                let d = delta.to_string();
                self.exec(&["arrow", &d]).await?;
            }
        }
        Ok(())
    }
}

fn lua_quote(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for ch in s.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\0' => out.push_str("\\0"),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}
