;;; rastrum-mode.el --- Major mode for Rastrum music scores -*- lexical-binding: t; -*-

;; Version: 0.1.0
;; Package-Requires: ((emacs "29.1"))
;; Keywords: languages, music
;; URL: https://github.com/fenneltheloon/rastrum
;; SPDX-License-Identifier: Apache-2.0

;;; Commentary:

;; Highlighting for Rastrum (.ras) files, and the language server
;; (`rastrum lsp') through Eglot, which comes with Emacs 29: diagnostics,
;; completion, hovers (eldoc), inlay hints, the outline (imenu), go to
;; definition.  Commands for the preview, export and profiling:
;;
;;   C-c C-p  `rastrum-preview'   open the live preview in the browser
;;   C-c C-e  `rastrum-export'    export PDF, SVG, PNG, MusicXML, MIDI, or every part
;;   C-c C-o  `rastrum-import'    read a MusicXML or MIDI file into a new score
;;   C-c C-r  `rastrum-profile'   time each phase of a compilation
;;   C-c C-f  `rastrum-follow-mode' the preview follows the cursor
;;
;; Setup:
;;
;;   (add-to-list 'load-path "/path/to/rastrum/editors/emacs")
;;   (require 'rastrum-mode)
;;   (add-hook 'rastrum-mode-hook #'eglot-ensure)
;;
;; With Emacs's tree-sitter support and the grammar built
;; (`M-x rastrum-install-grammar'), `rastrum-ts-mode' highlights with it.

;;; Code:

(require 'eglot nil t)

(defgroup rastrum nil
  "Rastrum music scores."
  :group 'languages
  :prefix "rastrum-")

(defcustom rastrum-server-command '("rastrum" "lsp")
  "The language server command."
  :type '(repeat string))

(defcustom rastrum-initialization-options
  '(:inlayHints (:barNumbers "every" :barPrefix "m." :pitches :json-false :durations :json-false)
    :preview (:followCursor t :syncScroll :json-false :openBrowser :json-false :port 0)
    :updateOn "type")
  "Settings sent to the language server (see the documentation's Editors chapter)."
  :type 'plist)

(defconst rastrum--dynamics
  "\\(?:p\\{1,6\\}\\|f\\{1,6\\}\\|mp\\|mf\\|sfz?\\|sffz\\|sfpp?\\|fp\\|fz\\|rfz?\\|sfzp\\|n\\|pf\\)")

(defconst rastrum--chord-symbol
  (let ((part "[A-G]\\(?:[^][ \t\n\"|(]\\|([^][()\"\n]*)\\)*"))
    (concat "\\(?:^\\|[^[:alnum:]#]\\)\\(N\\.C\\.?\\|NC\\|(?" part "\\(?:|" part "\\)*)?"
            "\\(?:[ \t]+\\(?:ped\\.?\\|pedal\\|bass\\|ionian\\|dorian\\|phrygian\\|lydian\\|mixolydian"
            "\\|aeolian\\|locrian\\|melodic minor\\|harmonic minor\\|whole tone\\)\\_>\\)?\\)"))
  "A chord symbol written without quotes (`Cmaj7', `Bb7(#9)/F', `F ped').")

(defun rastrum--in-chords-line (pos)
  "Whether POS is in a `#chords[ … ]' line or `#chord-symbol(…)[ … ]'."
  (let ((open (car (last (nth 9 (syntax-ppss pos))))))
    (and open
         (eq (char-after open) ?\[)
         (save-excursion
           (goto-char open)
           (looking-back "#ch\\(?:ords\\|ord-symbol\\)\\(?:([^)]*)\\)?" (line-beginning-position))))))

(defun rastrum--match-chord-symbol (limit)
  "Font-lock matcher for chord symbols in `#chords' lines, up to LIMIT."
  (let (found)
    (while (and (not found) (re-search-forward rastrum--chord-symbol limit t))
      (setq found (rastrum--in-chords-line (match-beginning 1))))
    found))

(defconst rastrum--numeral
  (concat "\\(?:^\\|[][ \t|]\\)\\(\\(?:[A-Ga-g][#b]*:[ \t]*\\)?(?[#bn]*"
          "\\(?:[IV]+\\|[iv]+\\|Ger\\|Cad\\|It\\|Fr\\|Ct\\|N\\)[^][ \t\n\"|]*\\)")
  "A Roman numeral written without quotes (`V7', `bVI', `G: V6/5').")

(defun rastrum--match-in (command regexp limit)
  "Find REGEXP in the brackets of a COMMAND (a regexp), up to LIMIT."
  (let ((case-fold-search nil) found)
    (while (and (not found) (re-search-forward regexp limit t))
      (setq found
            (save-excursion
              (save-match-data
                (let ((open (car (last (nth 9 (syntax-ppss (match-beginning 1)))))))
                  ;; Figures are in brackets of their own: look outside them.
                  (while (and open (eq (char-after open) ?<))
                    (setq open (nth 1 (syntax-ppss open))))
                  (and open
                       (eq (char-after open) ?\[)
                       (progn (goto-char open) t)
                       (looking-back (concat "#" command "\\(?:([^)]*)\\)?")
                                     (line-beginning-position))))))))
    found))

(defun rastrum--match-numeral (limit)
  "Font-lock matcher for numerals in `#numerals' and `#numeral', up to LIMIT."
  (rastrum--match-in "numerals?" rastrum--numeral limit))

(defun rastrum--match-figures (limit)
  "Font-lock matcher for figures in `#figured-bass' lines, up to LIMIT."
  (rastrum--match-in "figured-bass" "\\(<[^<>|\n]*>\\)" limit))

(defconst rastrum-font-lock-keywords
  `((rastrum--match-chord-symbol 1 font-lock-string-face)
    (rastrum--match-numeral 1 font-lock-string-face t)
    (rastrum--match-figures 1 font-lock-string-face t)
    ("#figures\\(?:([^)]*)\\)?\\[\\([^]\n]*\\)" 1 font-lock-string-face)
    ("#\\(?:let\\|include\\|set\\|show\\)\\_>" . font-lock-keyword-face)
    ;; In `#show score: it => { show names: none; it }'.
    ("\\(?:^\\|[{;:]\\)\\s-*\\(set\\|show\\)\\s-+[[:alpha:]@\"]" 1 font-lock-keyword-face)
    ("#\\(?:part\\|staff\\|voices\\|divisi\\|movement\\|global\\|lyrics\\|dynamics\\|chords\\|numerals\\|figured-bass\\|only\\|cue\\|tab\\)\\_>" . font-lock-keyword-face)
    (,(concat "#" rastrum--dynamics "\\_>") . font-lock-constant-face)
    (,(concat "\\S-\\(-!?" rastrum--dynamics "[<>]?\\)") 1 font-lock-constant-face)
    ("\\S-\\(-[<>!]\\)" 1 font-lock-constant-face)
    ;; `p#[*dolce*]': a text in markup that touches a dynamic.
    ("#\\(\\[[^]\n]*\\]\\)" 1 font-lock-string-face)
    ;; `"più"p', `#[*più*]p' and `p"dolce"<': what touches a text.
    (,(concat "\\(?:\"[^\"\n]*\"\\|#\\[[^]\n]*\\]\\)\\(" rastrum--dynamics "[<>]?\\|[<>]\\)\\(?:[][ \t\n()|@\"#]\\|$\\)") 1 font-lock-constant-face)
    ;; `#dynamic(after: "dolce")[p]'.
    (,(concat "#dynamic\\(?:([^\n]*)\\)?\\[\\(" rastrum--dynamics "\\|[<>]\\)") 1 font-lock-constant-face)
    ;; `#let pressure = line.with(zigzag)'.
    ("#let\\s-+[[:alpha:]][[:alnum:]_-]*\\s-*=\\s-*\\([[:alpha:]]+\\.with\\)(" 1 font-lock-function-name-face)
    ("\\S-\\(-[du]\\)\\_>" 1 font-lock-builtin-face)
    ("\\(?:^\\|[^[:alnum:]]\\)\\(#[[:alpha:]_][[:alnum:]_-]*\\)" 1 font-lock-function-name-face)
    ("#let\\s-+\\([[:alpha:]][[:alnum:]_-]*\\)" 1 font-lock-variable-name-face)
    ("#show\\s-+[[:alpha:]-]+\\.\\(where\\)(" 1 font-lock-function-name-face)
    ("@[[:alnum:]_][[:alnum:]_-]*" . font-lock-constant-face)
    ("\\([[:alpha:]_][[:alnum:]_-]*\\)\\s-*:" 1 'font-lock-property-name-face)
    ;; `#beamgroups(8: 6, 16: 4)': a note value as a name.
    ("[(,]\\s-*\\(8\\|16\\|32\\|64\\|128\\)\\s-*:\\s-" 1 'font-lock-property-name-face)
    ;; `#dynamic(along: (25%: "poco"))[<]': a place along it as a name.
    ("[(,]\\s-*\\([0-9.]+%\\)\\s-*:" 1 'font-lock-property-name-face)
    (":|:\\|:|\\||[|.:!]?" . font-lock-builtin-face)
    ("\\_<[rRsS]\\(?:0\\|1\\|2\\|4\\|8\\|16\\|32\\|64\\|128\\)?\\.*\\(?:\\*[0-9]+\\)?\\_>" . font-lock-builtin-face)
    ("\\_<[0-9]+\\(?:\\.[0-9]+\\)?\\(?:pt\\|mm\\|cm\\|in\\|em\\|deg\\|rad\\)\\_>" 0 'font-lock-number-face))
  "Highlighting for `rastrum-mode'.")

(defvar rastrum-mode-syntax-table
  (let ((st (make-syntax-table)))
    (modify-syntax-entry ?/ ". 124b" st)
    (modify-syntax-entry ?* ". 23n" st)
    (modify-syntax-entry ?\n "> b" st)
    (modify-syntax-entry ?\" "\"" st)
    (modify-syntax-entry ?# "_" st)
    (modify-syntax-entry ?- "_" st)
    (modify-syntax-entry ?' "_" st)
    (modify-syntax-entry ?< "(>" st)
    (modify-syntax-entry ?> ")<" st)
    st)
  "Syntax table for `rastrum-mode'.")

(defvar rastrum-mode-map
  (let ((m (make-sparse-keymap)))
    (define-key m (kbd "C-c C-p") #'rastrum-preview)
    (define-key m (kbd "C-c C-e") #'rastrum-export)
    (define-key m (kbd "C-c C-o") #'rastrum-import)
    (define-key m (kbd "C-c C-r") #'rastrum-profile)
    (define-key m (kbd "C-c C-f") #'rastrum-follow-mode)
    m)
  "Keymap for `rastrum-mode'.")

(defun rastrum--indent-line ()
  "Indent by bracket depth, two spaces a level."
  (let ((depth (save-excursion (beginning-of-line) (car (syntax-ppss)))))
    (save-excursion
      (beginning-of-line)
      (when (looking-at "\\s-*[])]") (setq depth (max 0 (1- depth)))))
    (indent-line-to (* 2 depth))))

(defun rastrum--syntax-propertize (start end)
  "Make blocks of Typst between START and END one string each.
A block starts with three backticks or more and `typst', and ends with as many
backticks."
  (goto-char start)
  ;; A block that starts before START goes on to its end.
  (let ((open (nth 8 (syntax-ppss))))
    (when (and open (eq (char-after open) ?`))
      (goto-char open)))
  (while (re-search-forward "\\(```+\\)typ\\(?:st\\)?\\_>" end t)
    (let ((from (match-beginning 0)) (ticks (match-string 1)))
      (unless (save-excursion (save-match-data (nth 8 (syntax-ppss from))))
        (put-text-property from (1+ from) 'syntax-table (string-to-syntax "|"))
        (if (search-forward ticks nil t)
            (put-text-property (1- (point)) (point) 'syntax-table (string-to-syntax "|"))
          (goto-char (point-max)))))))

;;;###autoload
(define-derived-mode rastrum-mode prog-mode "Rastrum"
  "Major mode for Rastrum music scores."
  (setq-local comment-start "// ")
  (setq-local comment-end "")
  (setq-local comment-start-skip "//+\\s-*")
  (setq-local indent-line-function #'rastrum--indent-line)
  (setq-local syntax-propertize-function #'rastrum--syntax-propertize)
  (add-hook 'syntax-propertize-extend-region-functions #'syntax-propertize-multiline nil t)
  (setq-local font-lock-defaults '(rastrum-font-lock-keywords)))

;;;###autoload
(add-to-list 'auto-mode-alist '("\\.ras\\'" . rastrum-mode))

;;; Tree-sitter

(defvar rastrum-ts-grammar-source
  '(rastrum "https://github.com/fenneltheloon/rastrum" "main" "editors/tree-sitter-rastrum/src")
  "Where `treesit-install-language-grammar' finds the grammar.")

(defun rastrum-install-grammar ()
  "Build and install the Rastrum tree-sitter grammar."
  (interactive)
  (add-to-list 'treesit-language-source-alist rastrum-ts-grammar-source)
  (treesit-install-language-grammar 'rastrum))

(defvar rastrum-ts-font-lock-rules
  (when (fboundp 'treesit-font-lock-rules)
    (treesit-font-lock-rules
     :language 'rastrum :feature 'comment
     '([(line_comment) (block_comment)] @font-lock-comment-face)
     :language 'rastrum :feature 'string
     '((string) @font-lock-string-face (content) @font-lock-string-face
       (typst_block) @font-lock-string-face)
     :language 'rastrum :feature 'keyword
     '(["#let" "#include" "#set" "#show"] @font-lock-keyword-face
       (command name: (command_name) @font-lock-function-name-face)
       (set_rule element: (word) @font-lock-type-face)
       (where_selector element: (word) @font-lock-type-face)
       (where) @font-lock-function-name-face)
     :language 'rastrum :feature 'constant
     '((label) @font-lock-constant-face
       (dynamic) @font-lock-constant-face
       (hairpin) @font-lock-constant-face
       (bowing) @font-lock-builtin-face
       (barline) @font-lock-builtin-face
       (rest) @font-lock-builtin-face)
     :language 'rastrum :feature 'property
     '((argument_name) @font-lock-property-name-face
       (let_binding name: (word) @font-lock-variable-name-face))
     :language 'rastrum :feature 'number
     '((number) @font-lock-number-face (fingering) @font-lock-number-face)))
  "Tree-sitter highlighting for `rastrum-ts-mode'.")

;;;###autoload
(define-derived-mode rastrum-ts-mode rastrum-mode "Rastrum[ts]"
  "Major mode for Rastrum scores, highlighted with tree-sitter."
  (when (and (fboundp 'treesit-ready-p) (treesit-ready-p 'rastrum))
    (treesit-parser-create 'rastrum)
    (setq-local treesit-font-lock-settings rastrum-ts-font-lock-rules)
    (setq-local treesit-font-lock-feature-list '((comment string keyword) (constant property number)))
    (treesit-major-mode-setup)))

;;; Language server

(with-eval-after-load 'eglot
  (add-to-list 'eglot-server-programs
               `((rastrum-mode rastrum-ts-mode) . (,@rastrum-server-command :initializationOptions ,rastrum-initialization-options))))

(defun rastrum--uri ()
  "The current file's URI, as Eglot writes it."
  (funcall (if (fboundp 'eglot-path-to-uri) 'eglot-path-to-uri 'eglot--path-to-uri) (buffer-file-name)))

(defun rastrum--command (command &rest args)
  "Run the server's COMMAND on the current buffer with ARGS; return its result."
  (unless (and (fboundp 'eglot-current-server) (eglot-current-server))
    (user-error "Start the language server first: M-x eglot"))
  (jsonrpc-request (eglot-current-server) :workspace/executeCommand
                   `(:command ,command :arguments ,(vconcat (cons (rastrum--uri) args)))))

(defvar rastrum--preview-url nil)

(defun rastrum--read-layout ()
  "Ask for a layout of the project's rastrum.toml."
  (let ((layouts (append (rastrum--command "rastrum.layouts") nil)))
    (unless layouts (user-error "The project's rastrum.toml defines no layouts"))
    (completing-read "Layout: " (mapcar (lambda (l) (plist-get l :id)) layouts) nil t)))

(defun rastrum-preview (&optional layout)
  "Open the live preview in the browser.  Click a note to jump to it.
With a prefix argument, ask for a LAYOUT of the project to show."
  (interactive (list (and current-prefix-arg (rastrum--read-layout))))
  (save-buffer)
  (let ((r (apply #'rastrum--command "rastrum.preview" (and layout (list layout)))))
    (setq rastrum--preview-url (plist-get r :url))
    (browse-url rastrum--preview-url)))

(defun rastrum-export (format &optional layout)
  "Export the score as FORMAT: pdf, svg, png, musicxml, mxl, mid, or parts.
With a prefix argument, ask for a LAYOUT of the project to export."
  (interactive (list (completing-read "Export as: " '("pdf" "svg" "png" "musicxml" "mxl" "mid" "parts") nil t nil nil "pdf")
                     (and current-prefix-arg (rastrum--read-layout))))
  (save-buffer)
  (let ((r (if (equal format "parts")
               (rastrum--command "rastrum.exportParts")
             (apply #'rastrum--command "rastrum.export" format (and layout (list layout))))))
    (message "Wrote %s" (mapconcat #'identity (or (append (plist-get r :paths) nil) (list (plist-get r :path))) ", "))))

;;;###autoload
(defun rastrum-import (file)
  "Read FILE, a MusicXML or MIDI file, into a new score beside it and visit it."
  (interactive (list (read-file-name "Import: " nil nil t)))
  (let ((file (expand-file-name file)))
    (with-temp-buffer
      (let ((status (call-process (car rastrum-server-command) nil t nil "import" file))
            (said (string-trim (buffer-string))))
        (unless (eq status 0) (user-error "%s" said))
        (find-file (concat (file-name-sans-extension file) ".ras"))
        (message "%s" said)))))

(defun rastrum-profile ()
  "Time each phase of a compilation."
  (interactive)
  (let ((r (rastrum--command "rastrum.profile")))
    (with-current-buffer (get-buffer-create "*rastrum profile*")
      (erase-buffer)
      (insert (plist-get r :markdown))
      (display-buffer (current-buffer)))))

(defun rastrum--reveal ()
  "Highlight the note at point in the preview."
  (when (and rastrum--preview-url (eglot-current-server))
    (let ((pos (eglot--pos-to-lsp-position)))
      (jsonrpc-async-request (eglot-current-server) :workspace/executeCommand
                             `(:command "rastrum.reveal" :arguments [,(rastrum--uri) ,pos])
                             :success-fn #'ignore :error-fn #'ignore))))

(define-minor-mode rastrum-follow-mode
  "The preview follows the cursor."
  :lighter " Follow"
  (if rastrum-follow-mode
      (add-hook 'post-command-hook #'rastrum--reveal nil t)
    (remove-hook 'post-command-hook #'rastrum--reveal t)))

(provide 'rastrum-mode)
;;; rastrum-mode.el ends here
