local M = {}

local record_result = ya.sync(function(_, req_id, json_str)
    _G.__maozi_bridge_results = _G.__maozi_bridge_results or {}
    _G.__maozi_bridge_results[tostring(req_id)] = tostring(json_str)
end)

local take_request = ya.sync(function(_, hint_id)
    local reqs = _G.__maozi_bridge_reqs
    if type(reqs) == "table" and hint_id and reqs[tostring(hint_id)] then
        local req = reqs[tostring(hint_id)]
        reqs[tostring(hint_id)] = nil
        return req
    end
    local q = _G.__maozi_bridge_queue
    if type(q) == "table" and #q > 0 then
        return table.remove(q, 1)
    end
    return nil
end)

local function json_escape(s)
    s = tostring(s or "")
    s = s:gsub("\\", "\\\\")
    s = s:gsub('"', '\\"')
    s = s:gsub("\b", "\\b")
    s = s:gsub("\f", "\\f")
    s = s:gsub("\n", "\\n")
    s = s:gsub("\r", "\\r")
    s = s:gsub("\t", "\\t")
    s = s:gsub("[%c]", function(c)
        return string.format("\\u%04x", string.byte(c))
    end)
    return '"' .. s .. '"'
end

local function json_array(arr)
    local out = {}
    for i = 1, #arr do
        out[i] = json_escape(arr[i])
    end
    return "[" .. table.concat(out, ",") .. "]"
end

local function json_pairs(pairs_arr)
    local out = {}
    for i = 1, #pairs_arr do
        local p = pairs_arr[i]
        out[i] = "[" .. json_escape(p[1]) .. "," .. json_escape(p[2]) .. "]"
    end
    return "[" .. table.concat(out, ",") .. "]"
end

local function strip_ansi(s)
    return tostring(s or ""):gsub("\27%[[0-9;?]*[ -/]*[@-~]", ""):gsub("\27%][^\7\27]*[\7\27]\\?", "")
end

local function flatten_text(v)
    if v == nil then
        return ""
    end
    local ty = type(v)
    if ty == "string" or ty == "number" or ty == "boolean" then
        return strip_ansi(tostring(v))
    end
    if ty == "table" then
        if v.__maozi_text ~= nil then
            return v.__maozi_text
        end
        if v.__maozi_lines ~= nil then
            return table.concat(v.__maozi_lines, "\n")
        end
        local parts = {}
        for i = 1, #v do
            parts[i] = flatten_text(v[i])
        end
        return table.concat(parts, "")
    end
    return strip_ansi(tostring(v))
end

local function split_lines(s)
    local lines = {}
    s = tostring(s or ""):gsub("\r\n", "\n"):gsub("\r", "\n")
    if s == "" then
        return lines
    end
    for line in (s .. "\n"):gmatch("(.-)\n") do
        lines[#lines + 1] = strip_ansi(line)
    end
    if #lines > 0 and lines[#lines] == "" and s:sub(-1) == "\n" then
        lines[#lines] = nil
    end
    return lines
end

local function chainable_mt()
    return {
        __index = function(self, key)
            if key == "fg" or key == "bg" or key == "style" or key == "bold" or key == "dim"
                or key == "italic" or key == "underline" or key == "reverse" or key == "blink"
                or key == "crossed" or key == "hidden" or key == "area" or key == "wrap"
                or key == "align" or key == "scroll" or key == "max_width" or key == "max_height"
                or key == "header" or key == "widths" or key == "row_spacing" or key == "col_spacing"
                or key == "column_spacing" or key == "highlight_style" or key == "height"
                or key == "top_margin" or key == "bottom_margin"
            then
                return function()
                    return self
                end
            end
            if key == "raw" then
                return function()
                    return self.__maozi_text or table.concat(self.__maozi_lines or {}, "\n")
                end
            end
            if key == "width" then
                return function()
                    return #(self.__maozi_text or "")
                end
            end
            return nil
        end,
        __tostring = function(self)
            return self.__maozi_text or table.concat(self.__maozi_lines or {}, "\n")
        end,
    }
end

local mt = chainable_mt()

local function make_span(s)
    return setmetatable({ __maozi_kind = "span", __maozi_text = flatten_text(s) }, mt)
end

local function make_line(arg)
    local txt = flatten_text(arg)
    return setmetatable({ __maozi_kind = "line", __maozi_text = txt }, mt)
end

local function make_text(arg)
    local lines = {}
    if type(arg) == "table" and arg.__maozi_lines == nil and arg.__maozi_text == nil then
        for i = 1, #arg do
            local item = arg[i]
            for _, l in ipairs(split_lines(flatten_text(item))) do
                lines[#lines + 1] = l
            end
        end
    else
        lines = split_lines(flatten_text(arg))
    end
    return setmetatable({ __maozi_kind = "text", __maozi_lines = lines }, mt)
end

local function make_row(cells)
    local cell_strs = {}
    if type(cells) == "table" then
        for i = 1, #cells do
            cell_strs[i] = flatten_text(cells[i])
        end
    end
    return setmetatable({ __maozi_kind = "row", __maozi_cells = cell_strs }, mt)
end

local function make_table(rows)
    local parsed_rows = {}
    if type(rows) == "table" then
        for i = 1, #rows do
            local r = rows[i]
            if type(r) == "table" and r.__maozi_cells ~= nil then
                parsed_rows[#parsed_rows + 1] = r.__maozi_cells
            elseif type(r) == "table" then
                local row_cells = {}
                for j = 1, #r do
                    row_cells[j] = flatten_text(r[j])
                end
                parsed_rows[#parsed_rows + 1] = row_cells
            else
                parsed_rows[#parsed_rows + 1] = { flatten_text(r) }
            end
        end
    end
    return setmetatable({ __maozi_kind = "table", __maozi_rows = parsed_rows }, mt)
end

local function collect_widget(widget, out_lines, out_rows)
    if widget == nil then
        return
    end
    if type(widget) == "table" then
        if widget.__maozi_kind == "text" and widget.__maozi_lines then
            for _, l in ipairs(widget.__maozi_lines) do
                out_lines[#out_lines + 1] = l
            end
            return
        end
        if widget.__maozi_kind == "line" or widget.__maozi_kind == "span" then
            out_lines[#out_lines + 1] = widget.__maozi_text or ""
            return
        end
        if widget.__maozi_kind == "table" and widget.__maozi_rows then
            for _, r in ipairs(widget.__maozi_rows) do
                if #r >= 2 then
                    out_rows[#out_rows + 1] = { r[1], table.concat(r, "  ", 2) }
                elseif #r == 1 then
                    out_lines[#out_lines + 1] = r[1]
                end
                out_lines[#out_lines + 1] = table.concat(r, "  |  ")
            end
            return
        end
        for i = 1, #widget do
            collect_widget(widget[i], out_lines, out_rows)
        end
        return
    end
    for _, l in ipairs(split_lines(flatten_text(widget))) do
        out_lines[#out_lines + 1] = l
    end
end

function M:entry(job)
    local args = job.args or {}
    local queued = take_request(args.req or args[1])
    local mode = tostring((queued and queued.mode) or args.mode or "peek")
    local plugin_name = tostring((queued and queued.plugin) or args.plugin or "")
    local path = tostring((queued and queued.path) or args.path or "")
    local req_id = tostring((queued and queued.req) or args.req or "0")
    local w = tonumber((queued and queued.w) or args.w) or 80
    local h = tonumber((queued and queued.h) or args.h) or 40
    local skip = tonumber((queued and queued.skip) or args.skip) or 0
    local mime = ((queued and queued.mime) or args.mime)
    if mime ~= nil then
        mime = tostring(mime)
    end

    local target_args = {}
    if queued and type(queued.args) == "table" then
        for i = 1, #queued.args do
            target_args[i] = queued.args[i]
        end
    else
        for i = 1, #args do
            target_args[i] = args[i]
        end
    end

    if plugin_name == "" or path == "" then
        local dbg = {}
        for k, v in pairs(args) do
            dbg[#dbg + 1] = tostring(k) .. "=" .. tostring(v)
        end
        table.sort(dbg)
        record_result(req_id, string.format('{"lines":[],"rows":[],"fallback_code":false,"error":%s}', json_escape("Missing plugin or path; args=" .. table.concat(dbg, ","))))
        return
    end

    local url = Url(path)
    local cha = fs.cha(url)
    local target_job = {
        file = {
            url = url,
            name = url.name,
            cha = cha,
            is_dir = cha and cha.is_dir or false,
        },
        area = (type(ui) == "table" and ui.Rect and ui.Rect({ x = 0, y = 0, w = w, h = h }))
            or { x = 0, y = 0, w = w, h = h },
        skip = skip,
        mime = mime,
        args = target_args,
    }

    local captured_lines = {}
    local captured_rows = {}
    local fallback_code = false
    local err_msg = nil

    local had_ui = type(_G.ui) == "table"
    if not had_ui then
        _G.ui = {}
    end

    local orig_pw, orig_pws, orig_pc, orig_st, orig_err
    local orig_span, orig_line, orig_text, orig_row, orig_table
    local patched = pcall(function()
        orig_pw = ya.preview_widget
        orig_pws = ya.preview_widgets
        orig_pc = ya.preview_code
        orig_st = ya.spot_table
        orig_err = ya.err
        orig_span = ui.Span
        orig_line = ui.Line
        orig_text = ui.Text
        orig_row = ui.Row
        orig_table = ui.Table

        ya.preview_widget = function(_, widget)
            collect_widget(widget, captured_lines, captured_rows)
        end
        ya.preview_widgets = function(_, widgets)
            collect_widget(widgets, captured_lines, captured_rows)
        end
        ya.preview_code = function()
            fallback_code = true
        end
        ya.spot_table = function(_, tbl)
            collect_widget(tbl, captured_lines, captured_rows)
        end
        ya.err = function(msg)
            err_msg = tostring(msg)
        end
        ui.Span = make_span
        ui.Line = make_line
        ui.Text = setmetatable({
            parse = function(s)
                return make_text(s)
            end,
        }, {
            __call = function(_, s)
                return make_text(s)
            end,
        })
        ui.Row = make_row
        ui.Table = make_table
    end)

    local ok, call_err = pcall(function()
        local plug = require(plugin_name)
        if mode == "spot" then
            if type(plug.spot) == "function" then
                plug:spot(target_job)
            elseif type(plug.peek) == "function" then
                plug:peek(target_job)
            else
                error("Plugin '" .. plugin_name .. "' has no spot() method")
            end
        else
            if type(plug.peek) == "function" then
                plug:peek(target_job)
            else
                error("Plugin '" .. plugin_name .. "' has no peek() method")
            end
        end
    end)

    if patched then
        pcall(function()
            ya.preview_widget = orig_pw
            ya.preview_widgets = orig_pws
            ya.preview_code = orig_pc
            ya.spot_table = orig_st
            ya.err = orig_err
            ui.Span = orig_span
            ui.Line = orig_line
            ui.Text = orig_text
            ui.Row = orig_row
            ui.Table = orig_table
        end)
    end

    if not ok then
        err_msg = tostring(call_err)
    end

    local payload = string.format(
        '{"lines":%s,"rows":%s,"fallback_code":%s,"error":%s}',
        json_array(captured_lines),
        json_pairs(captured_rows),
        fallback_code and "true" or "false",
        err_msg and json_escape(err_msg) or "null"
    )
    record_result(req_id, payload)
end

return M
