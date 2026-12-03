-- Shared Finder-like trash history for `restore.yazi` (used by both Yazi and Glaza)
ps.sub("trash", function(body)
  if not body or not body.urls or #body.urls == 0 then
    return
  end
  local home = os.getenv("HOME")
  if not home then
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
  _G.__glaza_trash_seq = (_G.__glaza_trash_seq or 0) + 1
  local ts = os.time()
  local batch = string.format("%d-%d-%d", ts, _G.__glaza_trash_seq, math.random(1000, 9999))
  for _, u in ipairs(body.urls) do
    local p = tostring(u):gsub("[\r\n\t]", "")
    if p ~= "" then
      f:write(string.format("%s\t%d\t%s\n", batch, ts, p))
    end
  end
  f:close()
end)
