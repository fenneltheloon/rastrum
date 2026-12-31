-- Rastrum for Neovim: the language server (`rastrum lsp`), the tree-sitter
-- grammar, and commands for the preview, export and profiling.
--
--   require("rastrum").setup({
--     cmd = { "rastrum", "lsp" },
--     settings = { inlayHints = { barNumbers = "every", pitches = false, durations = false } },
--     follow_cursor = true,   -- the preview highlights the note at the cursor
--   })
--
-- Commands: :RastrumPreview, :RastrumExport [pdf|svg|png|musicxml|mxl|mid|parts] [layout],
-- :RastrumImport {file}, :RastrumProfile, :RastrumFollow (toggle), :RastrumNew [template or players].

local M = {}

local defaults = {
  cmd = { "rastrum", "lsp" },
  settings = {
    inlayHints = { barNumbers = "every", barPrefix = "m.", pitches = false, durations = false },
    preview = { followCursor = true, syncScroll = false, openBrowser = false, port = 0 },
    compileArgs = {},
    updateOn = "type", -- or "save": check and update the preview on :write only
    debounce = 200,
  },
  follow_cursor = true,
  inlay_hints = true,
  treesitter = true,
}

M.config = vim.deepcopy(defaults)

local function client(bufnr)
  return vim.lsp.get_clients({ bufnr = bufnr or 0, name = "rastrum" })[1]
end

--- Run a server command on the current buffer.
local function execute(command, args, on_result)
  local c = client()
  if not c then
    vim.notify("rastrum: the language server is not running in this buffer", vim.log.levels.ERROR)
    return
  end
  c:request("workspace/executeCommand", { command = command, arguments = args }, function(err, result)
    if err then
      vim.notify("rastrum: " .. (err.message or vim.inspect(err)), vim.log.levels.ERROR)
    elseif on_result then
      on_result(result)
    end
  end, 0)
end

local function uri()
  return vim.uri_from_bufnr(0)
end

--- Preview the file, or a layout of the project's rastrum.toml.
function M.preview(layout)
  layout = layout ~= "" and layout or nil
  vim.cmd("silent! write")
  execute("rastrum.preview", { uri(), layout }, function(r)
    M.preview_url = r.url
    vim.notify("rastrum: preview at " .. r.url)
    if vim.ui.open then
      vim.ui.open(r.url)
    end
  end)
end

function M.export(format, layout)
  format = format ~= "" and format or "pdf"
  vim.cmd("silent! write")
  local cmd = format == "parts" and "rastrum.exportParts" or "rastrum.export"
  local args = format == "parts" and { uri() } or { uri(), format, layout }
  execute(cmd, args, function(r)
    vim.notify("rastrum: wrote " .. table.concat(r.paths or { r.path }, ", "))
  end)
end

--- Read a MusicXML or MIDI file into a new score beside it, and open that.
--- Works without the language server, which has no buffer yet to run in.
function M.import(file)
  file = vim.fn.fnamemodify(vim.fn.expand(file), ":p")
  vim.system({ M.config.cmd[1], "import", file }, { text = true }, vim.schedule_wrap(function(r)
    local said = vim.trim((r.stdout or "") .. (r.stderr or ""))
    if r.code ~= 0 then
      vim.notify("rastrum: " .. said, vim.log.levels.ERROR)
      return
    end
    vim.cmd.edit(vim.fn.fnameescape(vim.fn.fnamemodify(file, ":r") .. ".ras"))
    vim.notify("rastrum: " .. said)
  end))
end

function M.profile()
  execute("rastrum.profile", { uri() }, function(r)
    local lines = vim.split(r.markdown, "\n")
    vim.cmd("botright new")
    vim.api.nvim_buf_set_lines(0, 0, -1, false, lines)
    vim.bo.filetype = "markdown"
    vim.bo.buftype = "nofile"
    vim.bo.modified = false
  end)
end

--- `what` is a template, or the players in the shorthand of orchestras.
function M.new(what)
  execute("rastrum.templates", {}, function(templates)
    local function insert(t)
      vim.cmd("enew")
      vim.bo.filetype = "rastrum"
      if vim.snippet then
        vim.snippet.expand(t.snippet)
      else
        vim.api.nvim_buf_set_lines(0, 0, -1, false, vim.split(t.snippet:gsub("%${%d+:([^}]*)}", "%1"):gsub("%$%d", ""), "\n"))
      end
    end
    for _, t in ipairs(templates) do
      if t.id == what then
        return insert(t)
      end
    end
    if what and what ~= "" then
      return execute("rastrum.ensemble", { what }, function(r)
        vim.cmd("enew")
        vim.bo.filetype = "rastrum"
        vim.api.nvim_buf_set_lines(0, 0, -1, false, vim.split(r.source, "\n"))
        if #r.notes > 0 then
          vim.notify("rastrum: " .. table.concat(r.notes, " "))
        end
      end)
    end
    vim.ui.select(templates, { prompt = "Rastrum template", format_item = function(t) return t.title .. " — " .. t.doc end }, function(t)
      if t then insert(t) end
    end)
  end)
end

local function on_attach(c, bufnr)
  if M.config.inlay_hints and vim.lsp.inlay_hint then
    vim.lsp.inlay_hint.enable(true, { bufnr = bufnr })
  end
  local group = vim.api.nvim_create_augroup("rastrum_follow_" .. bufnr, { clear = true })
  vim.api.nvim_create_autocmd("CursorMoved", {
    group = group,
    buffer = bufnr,
    callback = function()
      if not (M.config.follow_cursor and M.preview_url) then return end
      local pos = vim.api.nvim_win_get_cursor(0)
      local line = vim.api.nvim_get_current_line()
      local character = vim.str_utfindex(line, "utf-16", pos[2])
      c:request("workspace/executeCommand", { command = "rastrum.reveal", arguments = { uri(), { line = pos[1] - 1, character = character } } }, function() end, bufnr)
    end,
  })
end

local function start(bufnr)
  local root = vim.fs.root(bufnr, { "rastrum.toml", ".git" }) or vim.fs.dirname(vim.api.nvim_buf_get_name(bufnr))
  vim.lsp.start({
    name = "rastrum",
    cmd = M.config.cmd,
    root_dir = root,
    init_options = M.config.settings,
    settings = { rastrum = M.config.settings },
    on_attach = on_attach,
  }, { bufnr = bufnr })
end

--- Register the tree-sitter parser with nvim-treesitter, if it is installed
--- (`:TSInstall rastrum` then builds it from this repository).
local function register_parser()
  local ok, parsers = pcall(require, "nvim-treesitter.parsers")
  if not ok then return end
  local info = {
    install_info = {
      url = "https://github.com/fenneltheloon/rastrum",
      location = "editors/tree-sitter-rastrum",
      files = { "src/parser.c" },
      branch = "main",
      queries = "editors/nvim/queries/rastrum",
    },
    filetype = "rastrum",
  }
  if type(parsers.get_parser_configs) == "function" then
    parsers.get_parser_configs().rastrum = info
  else
    -- nvim-treesitter `main` branch.
    parsers.rastrum = { install_info = { url = info.install_info.url, location = info.install_info.location, branch = "main", queries = info.install_info.queries }, tier = 3 }
  end
  if vim.treesitter.language and vim.treesitter.language.register then
    vim.treesitter.language.register("rastrum", "rastrum")
  end
end

function M.setup(opts)
  M.config = vim.tbl_deep_extend("force", vim.deepcopy(defaults), opts or {})
  M.config.settings.preview.followCursor = M.config.follow_cursor
  vim.filetype.add({ extension = { ras = "rastrum" } })
  if M.config.treesitter then register_parser() end
  vim.api.nvim_create_autocmd("FileType", {
    pattern = "rastrum",
    callback = function(ev)
      start(ev.buf)
      if M.config.treesitter then pcall(vim.treesitter.start, ev.buf, "rastrum") end
    end,
  })
  vim.api.nvim_create_user_command("RastrumPreview", function(a) M.preview(a.args) end, { nargs = "?", desc = "Open the Rastrum preview in the browser, of the file or a layout of the project" })
  vim.api.nvim_create_user_command("RastrumExport", function(a) M.export(a.fargs[1] or "", a.fargs[2]) end, {
    nargs = "*",
    complete = function() return { "pdf", "svg", "png", "musicxml", "mxl", "mid", "parts" } end,
    desc = "Export the score (pdf, svg, png, musicxml, mxl, mid, or parts for the full score and every part), or with a second argument a layout of the project",
  })
  vim.api.nvim_create_user_command("RastrumImport", function(a) M.import(a.args) end, { nargs = 1, complete = "file", desc = "Read a MusicXML or MIDI file into a new score" })
  vim.api.nvim_create_user_command("RastrumProfile", M.profile, { desc = "Time each phase of a compilation" })
  vim.api.nvim_create_user_command("RastrumFollow", function()
    M.config.follow_cursor = not M.config.follow_cursor
    vim.notify("rastrum: the preview " .. (M.config.follow_cursor and "follows" or "no longer follows") .. " the cursor")
  end, { desc = "Toggle the preview following the cursor" })
  vim.api.nvim_create_user_command("RastrumNew", function(a) M.new(a.args) end, { nargs = "*", desc = "New score from a template, or for players in shorthand" })
end

return M
