" Rastrum: comments and brackets.
setlocal commentstring=//\ %s
setlocal comments=s1:/*,mb:*,ex:*/,://
setlocal matchpairs+=<:>
setlocal shiftwidth=2 softtabstop=2 expandtab
let b:undo_ftplugin = "setlocal commentstring< comments< matchpairs< shiftwidth< softtabstop< expandtab<"
