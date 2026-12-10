--- @sync entry
-- Finder-like LIFO Trash restore plugin for Yazi & Maozi.
local M = {}

local function sh_quote(s)
  return "'" .. tostring(s):gsub("'", "'\\''") .. "'"
end

local function path_exists(p)
  return os.execute("test -e " .. sh_quote(p)) == true
end

local function trash_paths(home, target_os)
  if target_os == "macos" then
    return home .. "/.Trash", nil
  end
  local xdg_data = os.getenv("XDG_DATA_HOME") or (home .. "/.local/share")
  return xdg_data .. "/Trash/files", xdg_data .. "/Trash/info"
end

local function percent_decode(str)
  return (tostring(str):gsub("%%(%x%x)", function(hex)
    return string.char(tonumber(hex, 16))
  end))
end

local function find_xdg_match(files_dir, info_dir, orig_path)
  if not info_dir then
    return nil, nil
  end
  local h = io.popen("ls -1 " .. sh_quote(info_dir) .. " 2>/dev/null")
  if not h then
    return nil, nil
  end
  local matched_file, matched_info = nil, nil
  for name in h:lines() do
    local base = name:match("^(.+)%.trashinfo$")
    if base then
      local info_path = info_dir .. "/" .. name
      local f = io.open(info_path, "r")
      if f then
        for line in f:lines() do
          local val = line:match("^Path=(.+)$")
          if val and percent_decode(val) == orig_path then
            local cand = files_dir .. "/" .. base
            if path_exists(cand) then
              matched_file = cand
              matched_info = info_path
              break
            end
          end
        end
        f:close()
      end
      if matched_file then
        break
      end
    end
  end
  h:close()
  return matched_file, matched_info
end

local function find_in_trash(trash_dir, info_dir, orig_path, name, ts, target_os)
  local xdg_cand, xdg_info = find_xdg_match(trash_dir, info_dir, orig_path)
  if xdg_cand then
    return xdg_cand, xdg_info
  end

  local exact = trash_dir .. "/" .. name
  local stem, ext = name:match("^(.+)%.([^./]+)$")
  if not stem then
    stem = name
    ext = nil
  end

  local stat_cmd = target_os == "macos"
    and ("stat -f '%c\t%N' " .. sh_quote(trash_dir) .. "/* 2>/dev/null")
    or ("stat -c '%Y\t%n' " .. sh_quote(trash_dir) .. "/* 2>/dev/null")
  local handle = io.popen(stat_cmd)
  if not handle then
    return path_exists(exact) and exact or nil, nil
  end

  local best_path = nil
  local best_score = nil
  for line in handle:lines() do
    local ctime_str, cand = line:match("^(%d+)\t(.+)$")
    if cand then
      local base = cand:match("([^/]+)$")
      local matches = (base == name)
      if not matches and base then
        if ext then
          matches = base:sub(1, #stem + 1) == (stem .. " ") and base:sub(-(#ext + 1)) == ("." .. ext)
        else
          matches = base:sub(1, #stem + 1) == (stem .. " ")
        end
      end
      if matches then
        local ctime = tonumber(ctime_str) or 0
        local diff = math.abs(ctime - ts)
        if best_score == nil or diff < best_score or (diff == best_score and cand == exact) then
          best_score = diff
          best_path = cand
        end
      end
    end
  end
  handle:close()

  if best_path then
    return best_path, info_dir and (info_dir .. "/" .. (best_path:match("([^/]+)$") or "") .. ".trashinfo") or nil
  end
  return path_exists(exact) and exact or nil, nil
end

function M:entry()
  local target_os = ya.target_os and ya.target_os() or "macos"
  if target_os == "windows" then
    ya.notify({ title = "Restore", content = "Trash restore via restore.yazi is currently Unix-only", level = "warn" })
    return
  end

  local home = os.getenv("HOME")
  if not home then
    return
  end
  local log_path = home .. "/.local/state/yazi/trash_log.tsv"
  local f = io.open(log_path, "r")
  if not f then
    ya.notify({ title = "Restore", content = "Trash history is empty", level = "warn" })
    return
  end

  local entries = {}
  for line in f:lines() do
    local batch, ts_str, orig = line:match("^([^\t]+)\t(%d+)\t(.+)$")
    if orig then
      entries[#entries + 1] = { batch = batch, ts = tonumber(ts_str) or 0, orig = orig }
    else
      local ts2, orig2 = line:match("^(%d+)\t(.+)$")
      if orig2 then
        entries[#entries + 1] = { batch = ts2, ts = tonumber(ts2) or 0, orig = orig2 }
      end
    end
  end
  f:close()

  if #entries == 0 then
    ya.notify({ title = "Restore", content = "Trash history is empty", level = "warn" })
    return
  end

  local trash_dir, info_dir = trash_paths(home, target_os)
  local restored = {}
  local skipped_conflicts = {}

  while #entries > 0 do
    local target_batch = entries[#entries].batch
    local batch_items = {}
    while #entries > 0 and entries[#entries].batch == target_batch do
      batch_items[#batch_items + 1] = table.remove(entries)
    end

    local conflict_items = {}
    for _, item in ipairs(batch_items) do
      local orig = item.orig
      local name = orig:match("([^/]+)$")
      if name then
        local cand, cand_info = find_in_trash(trash_dir, info_dir, orig, name, item.ts, target_os)
        if cand then
          if path_exists(orig) then
            skipped_conflicts[#skipped_conflicts + 1] = name
            conflict_items[#conflict_items + 1] = item
          else
            local parent = orig:match("^(.*)/[^/]+$")
            if parent and parent ~= "" then
              os.execute("mkdir -p " .. sh_quote(parent))
            end
            local ok = os.rename(cand, orig)
            if not ok then
              ok = os.execute("mv -n " .. sh_quote(cand) .. " " .. sh_quote(orig)) == true
            end
            if ok then
              if cand_info and path_exists(cand_info) then
                os.remove(cand_info)
              end
              restored[#restored + 1] = orig
            else
              conflict_items[#conflict_items + 1] = item
            end
          end
        end
      end
    end

    -- Keep items that couldn't be restored due to target path conflict.
    for i = #conflict_items, 1, -1 do
      entries[#entries + 1] = conflict_items[i]
    end

    if #restored > 0 or #skipped_conflicts > 0 then
      break
    end
  end

  local wf = io.open(log_path, "w")
  if wf then
    for _, e in ipairs(entries) do
      wf:write(string.format("%s\t%d\t%s\n", e.batch, e.ts, e.orig))
    end
    wf:close()
  end

  if #restored > 0 then
    ya.emit("refresh", {})
    ya.emit("reveal", { Url(restored[1]) })
    local msg
    if #restored == 1 then
      msg = restored[1]:match("([^/]+)$") or restored[1]
    else
      msg = string.format("%d items restored", #restored)
    end
    ya.notify({ title = "Restored from Trash", content = msg, level = "info" })
  elseif #skipped_conflicts > 0 then
    ya.notify({
      title = "Restore blocked",
      content = "Already exists: " .. table.concat(skipped_conflicts, ", "),
      level = "error",
    })
  else
    ya.notify({ title = "Restore", content = "No matching trashed file found in Trash", level = "warn" })
  end
end

return M
