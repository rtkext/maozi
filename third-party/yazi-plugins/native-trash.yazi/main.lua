-- Native OS Trash deletion plugin for Yazi & Maozi (macOS /usr/bin/trash, Finder AppleScript, Linux gio/trash-put)
local M = {}

local function valid_backend(v)
  return v == "auto" or v == "trash" or v == "finder" or v == "gio"
end

local collect_targets = ya.sync(function()
  local active = cx.active
  local targets = {}
  local had_selected = false
  if active.selected then
    for _, item in pairs(active.selected) do
      local p = tostring(item.url or item)
      if p ~= "" then
        targets[#targets + 1] = p
      end
    end
    had_selected = #targets > 0
  end
  if #targets == 0 then
    local h = active.current and active.current.hovered
    if h and h.url then
      local p = tostring(h.url)
      if p ~= "" then
        targets[1] = p
      end
    end
  end
  return targets, had_selected, (maozi and maozi.is_gui == true) or false, _G.__maozi_native_trash_backend
end)

local finish_trash_ui = ya.sync(function(_, had_selected)
  if had_selected then
    ya.emit("escape", { select = true })
  end
  ya.emit("refresh", {})
end)

local function append_restore_log(paths)
  local home = os.getenv("HOME")
  if not home or #paths == 0 then
    return
  end
  local state_dir = home .. "/.local/state/yazi"
  local log_path = state_dir .. "/trash_log.tsv"
  local f = io.open(log_path, "a")
  if not f then
    os.execute("mkdir -p " .. string.format("%q", state_dir))
    f = io.open(log_path, "a")
  end
  if not f then
    return
  end
  _G.__maozi_trash_seq = (_G.__maozi_trash_seq or 0) + 1
  local ts = os.time()
  local batch = string.format("%d-%d-%d", ts, _G.__maozi_trash_seq, math.random(1000, 9999))
  for _, p in ipairs(paths) do
    local clean = tostring(p):gsub("[\r\n\t]", "")
    if clean ~= "" then
      f:write(string.format("%s\t%d\t%s\n", batch, ts, clean))
    end
  end
  f:close()
end

local function parse_backend(job, setup_backend)
  if job and type(job.args) == "table" then
    if valid_backend(job.args.backend) then
      return job.args.backend
    end
    for _, raw in ipairs(job.args) do
      local arg = tostring(raw or "")
      local val = arg:match("^%-%-backend=(.+)$") or arg:match("^backend=(.+)$")
      if val and valid_backend(val) then
        return val
      end
      if valid_backend(arg) then
        return arg
      end
    end
  end
  if valid_backend(setup_backend) then
    return setup_backend
  end
  local from_setup = _G.__maozi_native_trash_backend
  if valid_backend(from_setup) then
    return from_setup
  end
  local from_env = os.getenv("MAOZI_NATIVE_TRASH_BACKEND")
  if valid_backend(from_env) then
    return from_env
  end
  return "auto"
end

local push_gui_notice = ya.sync(function(_, title, content, level)
  if maozi and maozi.is_gui and type(maozi.notify) == "function" then
    maozi.notify(title, content, level or "info")
    return true
  end
  return false
end)

local function notify_msg(title, content, level)
  if not push_gui_notice(title, content, level) then
    ya.notify({ title = title, content = content, level = level or "info" })
  end
end

local function path_is_file(path)
  local f = io.open(path, "rb")
  if f then
    f:close()
    return true
  end
  return false
end

local function run_cmd_args(bin, prefix_args, targets)
  local cmd = Command(bin)
  for _, a in ipairs(prefix_args) do
    cmd = cmd:arg(a)
  end
  for _, p in ipairs(targets) do
    cmd = cmd:arg(p)
  end
  local out, err = cmd:stdin(Command.NULL):stdout(Command.PIPED):stderr(Command.PIPED):output()
  if not out then
    return false, tostring(err or ("Failed to launch " .. bin))
  end
  if not out.status.success then
    local detail = (out.stderr or ""):gsub("%s+$", "")
    if detail ~= "" then
      return false, string.format("%s failed (%s): %s", bin, tostring(out.status.code), detail)
    end
    return false, string.format("%s exited with code %s", bin, tostring(out.status.code))
  end
  return true, nil
end

local FINDER_TRASH_SCRIPT = [[
on run argv
  set itemList to {}
  repeat with p in argv
    set end of itemList to (POSIX file (contents of p) as alias)
  end repeat
  tell application "Finder"
    delete itemList
  end tell
end run
]]

local function trash_macos(backend, targets)
  if backend == "finder" then
    return run_cmd_args("/usr/bin/osascript", { "-e", FINDER_TRASH_SCRIPT, "--" }, targets)
  end
  if path_is_file("/usr/bin/trash") then
    return run_cmd_args("/usr/bin/trash", { "-s" }, targets)
  end
  if backend == "auto" then
    return run_cmd_args("/usr/bin/osascript", { "-e", FINDER_TRASH_SCRIPT, "--" }, targets)
  end
  return false, "/usr/bin/trash not found on this macOS version"
end

local function trash_unix(backend, targets)
  if backend == "gio" or backend == "auto" then
    local ok, err = run_cmd_args("gio", { "trash", "--" }, targets)
    if ok then
      return true, nil
    end
    if backend == "gio" then
      return false, err
    end
  end
  local ok_tp, err_tp = run_cmd_args("trash-put", { "--" }, targets)
  if ok_tp then
    return true, nil
  end
  local ok_kio, _ = run_cmd_args("kioclient5", { "move", "--noninteractive" }, { table.unpack(targets), "trash:/" })
  if ok_kio then
    return true, nil
  end
  return false, err_tp or "No native trash tool (gio / trash-put) found"
end

local function trash_windows(targets)
  local ps = [[
Add-Type -AssemblyName Microsoft.VisualBasic
foreach ($p in $args) {
  if (Test-Path -LiteralPath $p -PathType Container) {
    [Microsoft.VisualBasic.FileIO.FileSystem]::DeleteDirectory($p, 'OnlyErrorDialogs', 'SendToRecycleBin')
  } elseif (Test-Path -LiteralPath $p) {
    [Microsoft.VisualBasic.FileIO.FileSystem]::DeleteFile($p, 'OnlyErrorDialogs', 'SendToRecycleBin')
  }
}
]]
  return run_cmd_args("powershell.exe", { "-NoProfile", "-NonInteractive", "-Command", ps, "--" }, targets)
end

function M:setup(opts)
  if type(opts) == "table" and valid_backend(opts.backend) then
    _G.__maozi_native_trash_backend = opts.backend
  end
end

function M:entry(job)
  local targets, had_selected, is_gui, setup_backend = collect_targets()
  if not targets or #targets == 0 then
    return
  end

  local backend = parse_backend(job, setup_backend)
  local target_os = ya.target_os and ya.target_os() or "macos"
  local ok, err_msg
  if target_os == "macos" then
    ok, err_msg = trash_macos(backend, targets)
  elseif target_os == "windows" then
    ok, err_msg = trash_windows(targets)
  else
    ok, err_msg = trash_unix(backend, targets)
  end

  if ok then
    append_restore_log(targets)
    finish_trash_ui(had_selected)
    local msg = string.format("Moved %d item(s) to OS Trash", #targets)
    if not is_gui then
      ya.notify({ title = "Native Trash", content = msg, level = "info" })
    end
  else
    notify_msg("Native Trash failed", err_msg or "Unknown error", "error")
  end
end

return M
