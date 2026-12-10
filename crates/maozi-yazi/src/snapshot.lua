local active = cx.active
local folder = active.current
local loaded, err = folder.stage()
local hovered_url = folder.hovered and tostring(folder.hovered.url) or nil
local cwd_str = tostring(folder.cwd)

local static_badges = _G.__maozi_badges
local badge_providers = _G.__maozi_badge_providers
local has_providers = type(badge_providers) == "table" and #badge_providers > 0

local function normalize_badge(val)
    if type(val) == "string" and val ~= "" then
        return { text = val }
    elseif type(val) == "table" and val.text and tostring(val.text) ~= "" then
        return {
            text = tostring(val.text),
            color = val.color and tostring(val.color) or nil,
        }
    end
    return nil
end

local badge_ctx = has_providers and { cwd = cwd_str } or nil

local cursor = 0
local files = {}
if loaded and not err then
    for i = 1, #folder.files do
        local f = folder.files[i]
        local path = tostring(f.url)
        if hovered_url and path == hovered_url then
            cursor = i - 1
        end
        local badge = static_badges and normalize_badge(static_badges[path]) or nil
        if not badge and has_providers then
            badge_ctx.name = f.url.name
            badge_ctx.path = path
            badge_ctx.dir = f.cha.is_dir
            badge_ctx.hidden = f.cha.is_hidden
            badge_ctx.link = f.cha.is_link
            badge_ctx.exec = f.cha.is_exec
            badge_ctx.size = f.cha.len or 0
            for p = 1, #badge_providers do
                local ok_b, res_b = pcall(badge_providers[p].fn, badge_ctx)
                if ok_b then
                    badge = normalize_badge(res_b)
                    if badge then
                        break
                    end
                end
            end
        end
        files[i] = {
            name = f.url.name,
            path = path,
            dir = f.cha.is_dir,
            hidden = f.cha.is_hidden,
            link = f.cha.is_link,
            link_to = f.link_to and tostring(f.link_to) or nil,
            exec = f.cha.is_exec,
            size = f.cha.len or 0,
            mtime = f.cha.mtime,
            btime = f.cha.btime,
            perm = f.cha.perm and f.cha:perm() or nil,
            owner = f.cha.uid and (ya.user_name and ya.user_name(f.cha.uid) or tostring(f.cha.uid)) or nil,
            badge = badge,
        }
    end
end

local parent_files = {}
local pfolder = active.parent
if pfolder then
    local p_loaded, p_err = pfolder.stage()
    if p_loaded and not p_err then
        local total = #pfolder.files
        local start_i = 1
        local end_i = total
        if total > 400 then
            local found = 1
            for i = 1, total do
                if tostring(pfolder.files[i].url) == cwd_str then
                    found = i
                    break
                end
            end
            start_i = math.max(1, found - 200)
            end_i = math.min(total, start_i + 399)
        end
        for i = start_i, end_i do
            local pf = pfolder.files[i]
            parent_files[#parent_files + 1] = {
                name = pf.url.name,
                path = tostring(pf.url),
                dir = pf.cha.is_dir,
                hidden = pf.cha.is_hidden,
                link = pf.cha.is_link,
            }
        end
    end
end

local tabs = {}
if cx.tabs then
    local active_idx = cx.tabs.idx or 1
    for i = 1, #cx.tabs do
        local t = cx.tabs[i]
        local tcwd = tostring(t.current.cwd)
        local tname = (t.name and t.name ~= "" and tostring(t.name))
            or (t.current.cwd.name ~= "" and t.current.cwd.name)
            or tcwd
        tabs[i] = {
            index = i - 1,
            name = tname,
            cwd = tcwd,
            active = i == active_idx,
        }
    end
end

local selected = {}
if active.selected then
    for _, item in pairs(active.selected) do
        selected[#selected + 1] = tostring(item.url or item)
    end
end

local yanked_paths = {}
if cx.yanked then
    for _, item in pairs(cx.yanked) do
        yanked_paths[#yanked_paths + 1] = tostring(item.url or item)
    end
end

local pref = active.pref or {}

local plugin_notices = nil
if _G.__maozi_notices and #_G.__maozi_notices > 0 then
    plugin_notices = _G.__maozi_notices
    _G.__maozi_notices = {}
end

local plugin_statuses = nil
if type(_G.__maozi_statuses) == "table" then
    local list = {}
    for _, item in pairs(_G.__maozi_statuses) do
        if type(item) == "table" and item.text and tostring(item.text) ~= "" then
            list[#list + 1] = {
                id = tostring(item.id or ""),
                text = tostring(item.text),
                color = item.color and tostring(item.color) or nil,
            }
        end
    end
    if #list > 0 then
        table.sort(list, function(a, b) return a.id < b.id end)
        plugin_statuses = list
    end
end

local plugin_commands = nil
if type(_G.__maozi_commands) == "table" then
    local list = {}
    for name, item in pairs(_G.__maozi_commands) do
        if type(item) == "table" and type(item.fn) == "function" then
            list[#list + 1] = {
                name = tostring(item.name or name),
                desc = tostring(item.desc or ""),
                key = item.key and tostring(item.key) or nil,
            }
        end
    end
    if #list > 0 then
        table.sort(list, function(a, b) return a.name < b.name end)
        plugin_commands = list
    end
end

return {
    cwd = cwd_str,
    parent = folder.cwd.parent and tostring(folder.cwd.parent) or nil,
    cursor = cursor,
    hovered = hovered_url,
    pref = {
        sort_by = pref.sort_by or "natural",
        sort_sensitive = pref.sort_sensitive == true,
        sort_reverse = pref.sort_reverse == true,
        sort_dir_first = pref.sort_dir_first ~= false,
        sort_translit = pref.sort_translit == true,
        show_hidden = pref.show_hidden == true,
        linemode = pref.linemode or "size",
    },
    tabs = #tabs > 0 and tabs or nil,
    files = #files > 0 and files or nil,
    parent_files = #parent_files > 0 and parent_files or nil,
    selected = #selected > 0 and selected or nil,
    yanked = {
        is_cut = cx.yanked and cx.yanked.is_cut == true or false,
        paths = #yanked_paths > 0 and yanked_paths or nil,
    },
    plugin_notices = plugin_notices,
    plugin_statuses = plugin_statuses,
    plugin_commands = plugin_commands,
    init_error = _G.__maozi_init_error,
    loaded = loaded,
    error = err and tostring(err) or nil,
}
