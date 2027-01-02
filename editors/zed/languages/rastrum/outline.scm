(command
  name: (command_name) @context
  (#match? @context "^#(part|movement|staff|voices|divisi|global)$")
  arguments: (arguments . (_) @name)) @item
(let_binding "#let" @context name: (word) @name) @item
(set_rule "#set" @context element: (word) @name (#any-of? @name "score" "part" "lead-sheet")) @item
