use crate::client::Client;
use anyhow::{Context, Result, bail, ensure};
use glaza_platform::symlink_path;
use glaza_yazi_config::YaziConfig;
use portable_pty::{Child, CommandBuilder, MasterPty, PtySize, native_pty_system};
use std::{
    env, fs, io,
    path::{Path, PathBuf},
    process, thread,
    time::{SystemTime, UNIX_EPOCH},
};
use tempfile::TempDir;

const BRIDGE_PLUGIN_LUA: &str = include_str!("bridge.lua");

/// Minimum supported Yazi / `ya` binary version.
pub const VERSION: &str = "26.9.1";

fn parse_version_tuple(raw: &str) -> Option<(u64, u64, u64)> {
    let clean = raw
        .trim()
        .strip_prefix('v')
        .unwrap_or_else(|| raw.trim())
        .split(['-', '+'])
        .next()?;
    let mut parts = clean.split('.');
    let major = parts.next()?.parse::<u64>().ok()?;
    let minor = parts.next()?.parse::<u64>().ok()?;
    let patch = parts.next()?.parse::<u64>().ok()?;
    if parts.next().is_some() {
        return None;
    }
    Some((major, minor, patch))
}

fn is_supported_yazi_version(found: &str) -> bool {
    match (parse_version_tuple(found), parse_version_tuple(VERSION)) {
        (Some(cur), Some(min)) => cur >= min,
        _ => false,
    }
}

/// Manages a headless Yazi child process and its isolated PTY/runtime directory.
pub struct Session {
    pub(crate) child: Box<dyn Child + Send + Sync>,
    _pty: Box<dyn MasterPty + Send>,
    _home: TempDir,
    client: Client,
}

impl Session {
    /// Starts a new Yazi session in `cwd` with default configuration.
    pub fn start(cwd: &Path) -> Result<Self> {
        Self::start_with_config(cwd, &YaziConfig::default())
    }

    /// Starts a new Yazi session in `cwd` using the provided [`YaziConfig`].
    pub fn start_with_config(cwd: &Path, cfg: &YaziConfig) -> Result<Self> {
        let cwd = cwd
            .canonicalize()
            .with_context(|| format!("Cannot open {}", cwd.display()))?;
        ensure!(cwd.is_dir(), "{} is not a directory.", cwd.display());
        let (yazi, ya) = find_binaries()?;
        // Keep the DDS Unix socket path below macOS's length limit.
        let home = tempfile::Builder::new()
            .prefix("glaza-")
            .tempdir_in("/tmp")?;
        let root = home.path();
        let config = root.join("config");
        fs::create_dir(&config)?;
        fs::write(config.join("yazi.toml"), cfg.to_runtime_yazi_toml())?;
        mount_runtime_plugins(&config, cfg)?;
        let id = SystemTime::now()
            .duration_since(UNIX_EPOCH)?
            .as_micros()
            .to_string();

        let mut command = CommandBuilder::new(yazi);
        command.arg("--client-id");
        command.arg(&id);
        command.arg(&cwd);
        command.cwd(&cwd);
        command.env("TERM", "xterm-256color");
        command.env_remove("YAZI_ID");
        command.env_remove("YAZI_PID");
        command.env("YAZI_CONFIG_HOME", config);
        command.env("XDG_RUNTIME_DIR", root);
        command.env("TMPDIR", root);
        command.env("XDG_STATE_HOME", root.join("state"));
        command.env("XDG_CACHE_HOME", root.join("cache"));

        let pty = native_pty_system().openpty(PtySize::default())?;
        let mut reader = pty.master.try_clone_reader()?;
        // Yazi still renders to the PTY. Drain it without exposing terminal output to the UI.
        thread::Builder::new()
            .name("yazi-pty".into())
            .spawn(move || {
                let _ = io::copy(&mut reader, &mut io::sink());
            })?;
        let child = pty
            .slave
            .spawn_command(command)
            .context("Could not start Yazi")?;
        Ok(Self {
            child,
            _pty: pty.master,
            client: Client::new(ya, root.to_owned(), id),
            _home: home,
        })
    }

    /// Returns a cloneable RPC [`Client`] bound to this Yazi session.
    pub fn client(&self) -> Client {
        self.client.clone()
    }
}

fn mount_runtime_plugins(runtime_config: &Path, cfg: &YaziConfig) -> Result<()> {
    let plugins_dir = runtime_config.join("plugins");
    fs::create_dir_all(&plugins_dir)?;

    let bridge_dir = plugins_dir.join("glaza-bridge.yazi");
    fs::create_dir_all(&bridge_dir)?;
    fs::write(bridge_dir.join("main.lua"), BRIDGE_PLUGIN_LUA)?;

    if let Some(user_dir) = &cfg.config_dir
        && cfg.plugins_enabled
    {
        for plugin in &cfg.installed_plugins {
            if cfg.is_plugin_enabled(&plugin.name) && plugin.name != "glaza-bridge" {
                let dst = plugins_dir.join(format!("{}.yazi", plugin.name));
                let _ = symlink_path(&plugin.path, &dst);
            }
        }
        for item in ["package.toml", "flavors"] {
            let src = user_dir.join(item);
            if src.exists() {
                let _ = symlink_path(&src, &runtime_config.join(item));
            }
        }
    }

    let user_init = cfg
        .config_dir
        .as_ref()
        .filter(|_| cfg.plugins_enabled && cfg.has_init_lua)
        .map(|d| d.join("init.lua"))
        .filter(|p| p.is_file());
    fs::write(runtime_config.join("init.lua"), build_runtime_init_lua(user_init.as_deref()))?;
    Ok(())
}

fn build_runtime_init_lua(user_init: Option<&Path>) -> String {
    let mut lua = String::from(
        "_G.__glaza_notices = _G.__glaza_notices or {}\n\
_G.__glaza_bridge_results = _G.__glaza_bridge_results or {}\n\
_G.__glaza_badges = _G.__glaza_badges or {}\n\
_G.__glaza_badge_providers = _G.__glaza_badge_providers or {}\n\
_G.__glaza_statuses = _G.__glaza_statuses or {}\n\
_G.__glaza_commands = _G.__glaza_commands or {}\n\
_G.__glaza_init_error = nil\n\
\n\
local glaza = _G.glaza or {}\n\
glaza.is_gui = true\n\
glaza.api_version = 1\n\
\n\
function glaza.notify(title_or_opts, content, level)\n\
  if type(title_or_opts) == 'table' then\n\
    _G.__glaza_notices[#_G.__glaza_notices + 1] = {\n\
      title = tostring(title_or_opts.title or 'Glaza'),\n\
      content = tostring(title_or_opts.content or ''),\n\
      level = tostring(title_or_opts.level or 'info'),\n\
    }\n\
  else\n\
    _G.__glaza_notices[#_G.__glaza_notices + 1] = {\n\
      title = tostring(title_or_opts or 'Glaza'),\n\
      content = tostring(content or ''),\n\
      level = tostring(level or 'info'),\n\
    }\n\
  end\n\
end\n\
\n\
function glaza.set_badge(path, text, color)\n\
  if type(path) ~= 'string' or path == '' then return end\n\
  if text == nil or tostring(text) == '' then\n\
    _G.__glaza_badges[path] = nil\n\
    return\n\
  end\n\
  _G.__glaza_badges[path] = {\n\
    text = tostring(text),\n\
    color = color and tostring(color) or nil,\n\
  }\n\
end\n\
\n\
function glaza.clear_badges(path)\n\
  if type(path) == 'string' and path ~= '' then\n\
    _G.__glaza_badges[path] = nil\n\
  else\n\
    _G.__glaza_badges = {}\n\
  end\n\
end\n\
\n\
function glaza.badge_provider(name_or_fn, fn_maybe)\n\
  local key, fn\n\
  if type(name_or_fn) == 'function' then\n\
    key = '__anon_' .. tostring(#_G.__glaza_badge_providers + 1)\n\
    fn = name_or_fn\n\
  elseif type(name_or_fn) == 'string' then\n\
    key = name_or_fn\n\
    fn = fn_maybe\n\
  end\n\
  if key == nil then return end\n\
  for i = 1, #_G.__glaza_badge_providers do\n\
    if _G.__glaza_badge_providers[i].key == key then\n\
      if type(fn) == 'function' then\n\
        _G.__glaza_badge_providers[i].fn = fn\n\
      else\n\
        table.remove(_G.__glaza_badge_providers, i)\n\
      end\n\
      return\n\
    end\n\
  end\n\
  if type(fn) == 'function' then\n\
    _G.__glaza_badge_providers[#_G.__glaza_badge_providers + 1] = { key = key, fn = fn }\n\
  end\n\
end\n\
\n\
function glaza.set_status(id, text, color)\n\
  if type(id) ~= 'string' or id == '' then return end\n\
  if text == nil or tostring(text) == '' then\n\
    _G.__glaza_statuses[id] = nil\n\
    return\n\
  end\n\
  _G.__glaza_statuses[id] = {\n\
    id = id,\n\
    text = tostring(text),\n\
    color = color and tostring(color) or nil,\n\
  }\n\
end\n\
\n\
function glaza.clear_status(id)\n\
  if type(id) == 'string' and id ~= '' then\n\
    _G.__glaza_statuses[id] = nil\n\
  else\n\
    _G.__glaza_statuses = {}\n\
  end\n\
end\n\
\n\
function glaza.register_command(name, opts_or_fn, fn_maybe)\n\
  if type(name) ~= 'string' or name == '' then return end\n\
  local opts, fn = {}, nil\n\
  if type(opts_or_fn) == 'function' then\n\
    fn = opts_or_fn\n\
  elseif type(opts_or_fn) == 'table' then\n\
    opts = opts_or_fn\n\
    fn = fn_maybe or opts.fn or opts.run\n\
  end\n\
  if type(fn) ~= 'function' then\n\
    _G.__glaza_commands[name] = nil\n\
    return\n\
  end\n\
  _G.__glaza_commands[name] = {\n\
    name = name,\n\
    desc = opts.desc and tostring(opts.desc) or '',\n\
    key = opts.key and tostring(opts.key) or nil,\n\
    fn = fn,\n\
  }\n\
end\n\
\n\
function glaza.run_command(name, args)\n\
  local cmd = _G.__glaza_commands[name]\n\
  if not cmd or type(cmd.fn) ~= 'function' then\n\
    return false, 'Unknown glaza Lua command: ' .. tostring(name)\n\
  end\n\
  local ok, res = pcall(cmd.fn, args or {})\n\
  if not ok then\n\
    glaza.notify('Lua Command Error: ' .. tostring(name), tostring(res), 'error')\n\
  end\n\
  return ok, res\n\
end\n\
\n\
_G.glaza = glaza\n\
\n\
if ya and type(ya.notify) == 'function' then\n\
  local _orig_notify = ya.notify\n\
  ya.notify = function(opts)\n\
    if type(opts) == 'table' then\n\
      glaza.notify(opts.title or 'Yazi Plugin', opts.content or '', opts.level or 'info')\n\
    end\n\
    return pcall(_orig_notify, opts)\n\
  end\n\
end\n",
    );

    if let Some(path) = user_init {
        let escaped = path
            .to_string_lossy()
            .replace('\\', "\\\\")
            .replace('"', "\\\"");
        lua.push_str(&format!(
            "\nlocal _ok, _err = pcall(dofile, \"{escaped}\")\n\
if not _ok then\n\
  _G.__glaza_init_error = tostring(_err)\n\
end\n"
        ));
    }
    lua
}

impl Drop for Session {
    fn drop(&mut self) {
        if matches!(self.child.try_wait(), Ok(Some(_))) {
            return;
        }
        if let Err(error) = self.child.kill().and_then(|()| self.child.wait()) {
            eprintln!("Could not stop Yazi: {error}");
        }
    }
}

fn find_binaries() -> Result<(PathBuf, PathBuf)> {
    let path = env::var_os("PATH").unwrap_or_default();
    for dir in env::split_paths(&path).chain([
        PathBuf::from("/opt/homebrew/bin"),
        PathBuf::from("/usr/local/bin"),
    ]) {
        if !dir.is_absolute() {
            continue;
        }
        let yazi = dir.join("yazi");
        let ya = dir.join("ya");
        if [&yazi, &ya].into_iter().all(|bin| {
            bin.is_file()
                && process::Command::new(bin)
                    .arg("--version")
                    .output()
                    .is_ok_and(|out| {
                        out.status.success()
                            && String::from_utf8_lossy(&out.stdout).lines().any(|line| {
                                line.trim()
                                    .strip_prefix("Version:")
                                    .and_then(|s| s.split_whitespace().next())
                                    .is_some_and(is_supported_yazi_version)
                            })
                    })
        }) {
            return Ok((yazi, ya));
        }
    }
    bail!("Install yazi and ya >= {VERSION} in the same directory on PATH.")
}

#[cfg(test)]
mod tests {
    use super::Session;
    use std::{fs, process::Command};

    #[tokio::test]
    async fn navigates_in_yazi_and_reaps_the_session() {
        let root = tempfile::tempdir().unwrap();
        let start = root.path().canonicalize().unwrap();
        let sub = start.join("sub, каталог $HOME");
        fs::create_dir(&sub).unwrap();
        fs::write(start.join("hello.txt"), "").unwrap();
        fs::write(start.join(".hidden"), "").unwrap();

        let session = Session::start(&start).unwrap();
        let client = session.client();
        let initial = client.browse(None).await.unwrap();
        assert_eq!(initial.cwd, start.to_str().unwrap());
        assert_eq!(
            initial
                .files
                .iter()
                .map(|file| file.name.as_str())
                .collect::<Vec<_>>(),
            ["sub, каталог $HOME", "hello.txt"]
        );

        let empty = client.browse(Some(sub.to_str().unwrap())).await.unwrap();
        assert_eq!(empty.cwd, sub.to_str().unwrap());
        assert!(empty.files.is_empty());
        fs::write(sub.join("new.txt"), "").unwrap();
        let refreshed = tokio::time::timeout(std::time::Duration::from_secs(3), async {
            loop {
                let snapshot = client.browse(None).await.unwrap();
                if snapshot.files.iter().any(|file| file.name == "new.txt") {
                    break snapshot;
                }
                tokio::time::sleep(std::time::Duration::from_millis(80)).await;
            }
        })
        .await
        .expect("Yazi did not report the new file");
        let parent = refreshed.parent.as_deref().unwrap();
        assert_eq!(client.browse(Some(parent)).await.unwrap().cwd, initial.cwd);

        let pid = session.child.process_id().unwrap();
        drop(session);
        assert!(
            !Command::new("/bin/kill")
                .args(["-0", &pid.to_string()])
                .output()
                .unwrap()
                .status
                .success(),
            "Yazi still running after closing the session"
        );
    }

    #[tokio::test]
    async fn runs_popular_yazi_plugins_and_glaza_lua_api() {
        use crate::{Action, PluginBridgeRequest};
        use glaza_yazi_config::{YaziConfig, install_bundled_plugin_to};

        let work_root = tempfile::tempdir().unwrap();
        let work = work_root.path().canonicalize().unwrap();
        let subdir = work.join("01_subdir");
        let main_rs = work.join("main.rs");
        let audio = work.join("track.flac");
        fs::create_dir(&subdir).unwrap();
        fs::write(&main_rs, "fn main() {}\n").unwrap();
        fs::write(&audio, "fLaC").unwrap();

        let yazi_dir = tempfile::tempdir().unwrap();
        let plugins = yazi_dir.path().join("plugins");

        // 1. Popular functional plugin: smart-enter.yazi (M:entry)
        fs::create_dir_all(plugins.join("smart-enter.yazi")).unwrap();
        fs::write(
            plugins.join("smart-enter.yazi/main.lua"),
            r#"
local M = {}
local enter_hovered = ya.sync(function()
    local h = cx.active.current.hovered
    if h and h.cha.is_dir then
        ya.emit("enter", {})
    end
end)
function M:entry()
    enter_hovered()
end
return M
"#,
        )
        .unwrap();

        // 2. Popular setup plugin: full-border.yazi (M:setup)
        fs::create_dir_all(plugins.join("full-border.yazi")).unwrap();
        fs::write(
            plugins.join("full-border.yazi/main.lua"),
            "return { setup = function(_, opts) _G.__full_border_type = opts and opts.type or 'plain' end }\n",
        )
        .unwrap();

        // 3. Popular previewer plugin: piper.yazi (M:peek + ANSI strip + preview_code fallback)
        fs::create_dir_all(plugins.join("piper.yazi")).unwrap();
        fs::write(
            plugins.join("piper.yazi/main.lua"),
            r#"
local M = {}
function M:peek(job)
    if job.args[1] == "--fallback" then
        ya.preview_code(job)
        return
    end
    local widget = ui.Text.parse("\27[32mHeader\27[0m\nfile=" .. tostring(job.file.url.name) .. " arg=" .. tostring(job.args[1] or ""))
    ya.preview_widget(job, widget:area(job.area))
end
return M
"#,
        )
        .unwrap();

        // 4. Popular spotter plugin: exifaudio.yazi (M:spot + ui.Table/ui.Row)
        fs::create_dir_all(plugins.join("exifaudio.yazi")).unwrap();
        fs::write(
            plugins.join("exifaudio.yazi/main.lua"),
            r#"
local M = {}
function M:spot(job)
    ya.spot_table(job, ui.Table({
        ui.Row({ "Codec", "FLAC" }),
        ui.Row({ "Sample Rate", "48 kHz" }),
    }):area(job.area))
end
return M
"#,
        )
        .unwrap();

        // 4.5. Popular functional plugin with args: chmod.yazi (M:entry receiving args)
        fs::create_dir_all(plugins.join("chmod.yazi")).unwrap();
        fs::write(
            plugins.join("chmod.yazi/main.lua"),
            r#"
local set_notice = ya.sync(function(_, arg_val)
    glaza.notify("Chmod", "mode=" .. tostring(arg_val), "info")
end)
return {
    entry = function(_, job)
        set_notice(job.args and job.args[1] or "none")
    end,
}
"#,
        )
        .unwrap();

        // 4b. Zero-arg async plugin returning nil (regression for Yazi `dds` `pub_to` timeout).
        fs::create_dir_all(plugins.join("noop.yazi")).unwrap();
        fs::write(
            plugins.join("noop.yazi/main.lua"),
            "return { entry = function() end }\n",
        )
        .unwrap();

        // 5. Third-party restore.yazi & native-trash.yazi installed dynamically from repo disk
        install_bundled_plugin_to(yazi_dir.path(), "restore", true).unwrap();
        install_bundled_plugin_to(yazi_dir.path(), "native-trash", true).unwrap();

        // Wire init.lua with full-border setup + git-style _G.glaza extensions
        let existing_init = fs::read_to_string(yazi_dir.path().join("init.lua")).unwrap_or_default();
        fs::write(
            yazi_dir.path().join("init.lua"),
            format!(
                r#"{existing_init}
require("full-border"):setup({{ type = "ROUNDED" }})
if glaza and glaza.is_gui then
    glaza.set_status("git", "main*", "green")
    glaza.badge_provider("rust", function(f)
        if not f.dir and f.name:match("%.rs$") then
            return {{ text = "RS", color = "amber" }}
        end
    end)
    glaza.register_command("mark_reviewed", {{ desc = "Mark file reviewed" }}, function(args)
        local target = args[1]
        if target then
            glaza.set_badge(target, "OK", "green")
            ya.notify({{ title = "Review", content = "Marked " .. target, level = "info" }})
            return "Marked reviewed"
        end
    end)
end
"#
            ),
        )
        .unwrap();

        let cfg = YaziConfig::load_from_dir(yazi_dir.path());
        let session = Session::start_with_config(&work, &cfg).unwrap();
        let client = session.client();

        // Initial snapshot: init.lua succeeded, _G.glaza statuses/badges/commands are populated.
        let snap = client.browse(None).await.unwrap();
        assert_eq!(snap.init_error, None);
        assert_eq!(snap.plugin_statuses.len(), 1);
        assert_eq!(snap.plugin_statuses[0].id, "git");
        assert_eq!(snap.plugin_statuses[0].text, "main*");
        assert!(snap
            .plugin_commands
            .iter()
            .any(|c| c.name == "mark_reviewed" && c.desc == "Mark file reviewed"));

        let rs_entry = snap.files.iter().find(|e| e.name == "main.rs").unwrap();
        assert_eq!(
            rs_entry.badge.as_ref().map(|b| (b.text.as_str(), b.color.as_deref())),
            Some(("RS", Some("amber")))
        );

        // Execute smart-enter plugin on hovered subdirectory (`01_subdir` sorts first).
        let after_enter = client
            .dispatch(Action::Plugin {
                name: "smart-enter".into(),
                args: Vec::new(),
            })
            .await
            .unwrap();
        assert_eq!(after_enter.cwd, subdir.to_str().unwrap());
        let back = client.dispatch(Action::Leave).await.unwrap();
        assert_eq!(back.cwd, work.to_str().unwrap());

        // Bridge piper.yazi previewer (both widget capture & code fallback).
        let peek_out = client
            .run_plugin_bridge(PluginBridgeRequest {
                mode: "peek",
                plugin_run: "piper -- demo-flag",
                path: main_rs.to_str().unwrap(),
                mime: Some("text/x-rust"),
                cols: 80,
                rows: 24,
                skip: 0,
            })
            .await
            .unwrap();
        assert_eq!(peek_out.error, None);
        assert_eq!(peek_out.lines, vec!["Header", "file=main.rs arg=demo-flag"]);

        let fallback_out = client
            .run_plugin_bridge(PluginBridgeRequest {
                mode: "peek",
                plugin_run: "piper -- --fallback",
                path: main_rs.to_str().unwrap(),
                mime: Some("text/x-rust"),
                cols: 80,
                rows: 24,
                skip: 0,
            })
            .await
            .unwrap();
        assert!(fallback_out.fallback_code);

        // Bridge exifaudio.yazi spotter table output.
        let spot_out = client
            .run_plugin_bridge(PluginBridgeRequest {
                mode: "spot",
                plugin_run: "exifaudio",
                path: audio.to_str().unwrap(),
                mime: Some("audio/flac"),
                cols: 72,
                rows: 24,
                skip: 0,
            })
            .await
            .unwrap();
        assert_eq!(spot_out.error, None);
        assert_eq!(
            spot_out.rows,
            vec![
                ("Codec".to_owned(), "FLAC".to_owned()),
                ("Sample Rate".to_owned(), "48 kHz".to_owned()),
            ]
        );

        // Execute chmod-style functional plugin with arguments (`plugin chmod -- 755`).
        let first_chmod = client
            .dispatch(Action::Plugin {
                name: "chmod".into(),
                args: vec!["--".into(), "755".into()],
            })
            .await
            .unwrap();
        let mut seen_notices = first_chmod.plugin_notices;
        if !seen_notices
            .iter()
            .any(|n| n.title == "Chmod" && n.content == "mode=755")
        {
            let polled = tokio::time::timeout(std::time::Duration::from_secs(1), async {
                loop {
                    let s = client.browse(None).await.unwrap();
                    seen_notices.extend(s.plugin_notices);
                    if seen_notices
                        .iter()
                        .any(|n| n.title == "Chmod" && n.content == "mode=755")
                    {
                        break;
                    }
                    tokio::time::sleep(std::time::Duration::from_millis(30)).await;
                }
            })
            .await;
            assert!(
                polled.is_ok(),
                "chmod plugin did not deliver args[1]='755'; notices={seen_notices:?}"
            );
        }

        // Execute registered _G.glaza Lua command -> sets static badge + ya.notify toast.
        let after_lua = client
            .dispatch(Action::LuaCommand {
                name: "mark_reviewed".into(),
                args: vec![audio.to_str().unwrap().to_owned()],
            })
            .await
            .unwrap();
        assert_eq!(after_lua.notice.as_deref(), Some("Marked reviewed"));
        assert!(after_lua
            .plugin_notices
            .iter()
            .any(|n| n.title == "Review" && n.content.contains("track.flac")));
        let audio_entry = after_lua.files.iter().find(|e| e.name == "track.flac").unwrap();
        assert_eq!(
            audio_entry.badge.as_ref().map(|b| (b.text.as_str(), b.color.as_deref())),
            Some(("OK", Some("green")))
        );

        // Zero-arg async plugins returning nil must complete rapidly across repeated calls.
        for _ in 0..2 {
            client
                .dispatch(Action::Plugin {
                    name: "noop".into(),
                    args: Vec::new(),
                })
                .await
                .unwrap();
        }

        // 6. Execute bundled native-trash.yazi sequentially (hovered + multi-selected) & Undo restore.
        let _ = client.browse(None).await.unwrap();
        let after_hover = client
            .dispatch(Action::HoverIndex {
                index: after_lua
                    .files
                    .iter()
                    .position(|e| e.name == "track.flac")
                    .unwrap(),
            })
            .await
            .unwrap();
        assert_eq!(after_hover.hovered.as_deref(), Some(audio.to_str().unwrap()));

        let trashed_snap = client
            .dispatch(Action::Plugin {
                name: "native-trash".into(),
                args: Vec::new(),
            })
            .await
            .unwrap();
        assert!(
            !audio.exists(),
            "native-trash plugin should move track.flac to OS Trash; notices={:?} snap_notice={:?}",
            trashed_snap.plugin_notices,
            trashed_snap.notice
        );
        let undone_snap = client.dispatch(Action::Undo).await.unwrap();
        assert!(
            audio.exists(),
            "Cmd+Z undo should restore track.flac from Trash; trashed_notice={:?} undone_notice={:?} plugin_notices={:?}",
            trashed_snap.notice,
            undone_snap.notice,
            trashed_snap.plugin_notices
        );
        assert!(undone_snap.files.iter().any(|e| e.name == "track.flac"));

        let second_trash = client
            .dispatch(Action::SelectPaths {
                paths: vec![
                    main_rs.to_string_lossy().into_owned(),
                    audio.to_string_lossy().into_owned(),
                ],
            })
            .await
            .unwrap();
        assert_eq!(second_trash.selected.len(), 2);
        let multi_trashed = client
            .dispatch(Action::Plugin {
                name: "native-trash".into(),
                args: Vec::new(),
            })
            .await
            .unwrap();
        assert!(!main_rs.exists() && !audio.exists(), "multi-select native-trash should move both files");
        assert!(multi_trashed.selected.is_empty(), "selection should clear after trash");
        let multi_undone = client.dispatch(Action::Undo).await.unwrap();
        assert!(main_rs.exists() && audio.exists(), "Undo should restore both multi-trashed files");
        assert_eq!(multi_undone.cwd, work.to_str().unwrap());

        drop(session);
    }

    #[tokio::test]
    async fn isolates_broken_user_init_lua_without_crashing_session() {
        use glaza_yazi_config::YaziConfig;

        let work_root = tempfile::tempdir().unwrap();
        let work = work_root.path().canonicalize().unwrap();
        fs::write(work.join("hello.txt"), "ok").unwrap();

        let yazi_dir = tempfile::tempdir().unwrap();
        fs::write(
            yazi_dir.path().join("init.lua"),
            "require(\"missing-plugin-for-test\"):setup()\n",
        )
        .unwrap();

        let cfg = YaziConfig::load_from_dir(yazi_dir.path());
        let session = Session::start_with_config(&work, &cfg).unwrap();
        let snap = session.client().browse(None).await.unwrap();
        assert_eq!(snap.cwd, work.to_str().unwrap());
        assert_eq!(snap.files.len(), 1);
        assert!(
            snap.init_error
                .as_deref()
                .is_some_and(|e| e.contains("missing-plugin-for-test")),
            "expected init_error mentioning missing-plugin-for-test, got {:?}",
            snap.init_error
        );
    }

    #[tokio::test]
    async fn cuts_visual_multi_selection_enters_dir_and_pastes() {
        use crate::Action;

        let root = tempfile::tempdir().unwrap();
        let work = root.path().canonicalize().unwrap();
        let dest = work.join("00_dest");
        fs::create_dir(&dest).unwrap();
        let files: Vec<std::path::PathBuf> = (1..=5)
            .map(|i| {
                let p = work.join(format!("item_{i}.txt"));
                fs::write(&p, format!("payload {i}")).unwrap();
                p
            })
            .collect();

        let session = Session::start(&work).unwrap();
        let client = session.client();
        let initial = client.browse(None).await.unwrap();
        assert_eq!(initial.files[0].name, "00_dest");

        let selected_paths: Vec<String> = files
            .iter()
            .map(|p| p.to_string_lossy().into_owned())
            .collect();

        // Simulate visual selection across 5 files followed immediately by cut (`x`), enter dir (`l`), paste (`p`).
        let after_sel = client
            .dispatch(Action::SelectPaths {
                paths: selected_paths.clone(),
            })
            .await
            .unwrap();
        assert_eq!(after_sel.selected.len(), 5);

        let after_cut = client
            .dispatch(Action::Yank {
                cut: true,
                paths: selected_paths.clone(),
            })
            .await
            .unwrap();
        assert!(after_cut.yanked.is_cut);
        assert_eq!(after_cut.yanked.paths.len(), 5);

        let in_dest = client
            .browse(Some(dest.to_str().unwrap()))
            .await
            .unwrap();
        assert_eq!(in_dest.cwd, dest.to_str().unwrap());
        assert_eq!(in_dest.yanked.paths.len(), 5);

        let after_paste = client
            .dispatch(Action::Paste { force: false })
            .await
            .unwrap();
        assert!(after_paste.can_undo);
        for (i, orig) in files.iter().enumerate() {
            assert!(!orig.exists(), "source {} should be moved", orig.display());
            let moved = dest.join(format!("item_{}.txt", i + 1));
            assert!(moved.is_file(), "dest {} must exist", moved.display());
        }
    }

    #[test]
    fn yazi_version_check_accepts_minimum_and_newer_releases() {
        assert!(super::is_supported_yazi_version("26.9.1"));
        assert!(super::is_supported_yazi_version("26.10.0"));
        assert!(super::is_supported_yazi_version("v27.0.0"));
        assert!(super::is_supported_yazi_version("26.9.2-nightly"));
        assert!(!super::is_supported_yazi_version("26.9.0"));
        assert!(!super::is_supported_yazi_version("25.5.31"));
        assert!(!super::is_supported_yazi_version("unknown"));
    }
}
