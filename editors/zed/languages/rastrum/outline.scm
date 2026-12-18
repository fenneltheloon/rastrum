(command
  name: (command_name) @context
  (#match? @context "^#(part|movement|staff|voices|divisi|global|score|parts)$")
  arguments: (arguments . (_) @name)) @item
(let_binding "#let" @context name: (word) @name) @item
