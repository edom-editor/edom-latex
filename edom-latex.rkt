#lang control
;;; edom-latex.rkt --- LaTeX as AUCTeX builds it: the build, its errors and the PDF
;;
;; AUCTeX's commands for building a LaTeX document and viewing it in edom's PDF viewer,
;; under AUCTeX's and pdf-tools' names (docs/spec/packages/latex.md). A buffer in
;; latex-mode gets `edom-latex-mode`, whose keymap is AUCTeX's LaTeX-mode-map: the C-c keys
;; in every evil state. `TeX-command-master` runs latexmk (or tectonic) on the document's
;; master file through the core's process buffers, only where the owner trusts the code;
;; the log is read when the run ends, its issues set as the core's location list (M-g n,
;; C-c `) and listed in *TeX errors*; `TeX-view` shows the PDF beside and runs SyncTeX's
;; forward search. Nothing waits: a build ends in a function of its own.

(define-package edom-latex
  #:version "0.2"
  #:description "LaTeX: build, errors and the PDF (AUCTeX)"
  #:powers ((process "latexmk") (process "tectonic") files)
  #:exports (#:commands (TeX-command-master TeX-command-run-all TeX-view pdf-sync-forward-search
                         TeX-kill-job TeX-next-error TeX-previous-error
                         TeX-recenter-output-buffer TeX-error-overview
                         TeX-error-overview-goto-source))
  #:provides ((tex #:settings ((TeX-engine edom-latex-engine))
                   #:functions (TeX-master-file TeX-master-directory))
              latex))

(define-setting build-program 'latexmk
  "The program TeX-command-master builds with: latexmk (latexmk -pdf -synctex=1
-interaction=nonstopmode -file-line-error ./MASTER.tex) or tectonic (tectonic -X compile
--synctex --keep-logs ./MASTER.tex). When latexmk is not found, tectonic is run."
  #:type (choice latexmk tectonic))
(define-setting engine 'default
  "The TeX engine latexmk runs, AUCTeX's TeX-engine: default (pdflatex, latexmk -pdf),
xetex (-pdfxe) or luatex (-pdflua). Tectonic has its own."
  #:type (choice default xetex luatex))
(define-setting shell-escape-directories '()
  "The directories whose documents are built with -shell-escape (\\write18 runs any
program): a master in one of them or below, links followed. Elsewhere TeX's restricted
default holds; nothing a document says adds it."
  #:type (list-of path))
(define-setting build-timeout 600
  "The longest a build may run, in seconds (at most a day; 0 or less is 600); it is
stopped after that."
  #:type int)

(define output-buffer "*TeX output*")
(define errors-buffer "*TeX errors*")
(define output-max 1048576)   ; the build's output kept, in characters: its last 1 Mi
(define log-read-max 8388608) ; the most of a log read: 8 Mi characters
(define issues-max 1000)
(define message-max 500)
(define files-depth-max 1000)
(define scan-files-max 50)
(define scan-chars-max 65536)

;; ----- buffers and keys ----------------------------------------------------------------

(define-minor-mode edom-latex-mode
  "AUCTeX's keys in a LaTeX buffer (LaTeX-mode-map): on exactly while the buffer's major
mode is latex-mode or derives from it."
  #:keymap LaTeX-mode-map)

(define (latex-buffer?) (if (derived-mode-p 'latex-mode) #t #f))

;; The keys follow the buffer's major mode (R1).
(define (attach)
  (define want (latex-buffer?))
  (unless (eq? want (if edom-latex-mode #t #f))
    (setq-local edom-latex-mode want)))
(add-hook 'after-change-major-mode-hook attach)
;; The LaTeX buffers there were before the package loaded, once it has.
(define (attach-all package)
  (when (equal? package "edom-latex")
    (for-each (lambda (b) (with-current-buffer (car b) (when (latex-buffer?) (attach))))
              (buffer-list))))
(add-hook 'after-load-functions attach-all)

(define (require-latex-buffer)
  (unless (latex-buffer?) (user-error "This is not a LaTeX buffer")))

;; ----- the master ------------------------------------------------------------------------

;; TEXT without its comments: % to the end of the line, unless escaped.
(define (uncommented text)
  (let loop ([cs (string->list text)] [escaped #f] [comment #f] [out '()])
    (cond [(null? cs) (list->string (reverse out))]
          [(char=? (car cs) #\newline) (loop (cdr cs) #f #f (cons (car cs) out))]
          [comment (loop (cdr cs) #f #t out)]
          [(and (char=? (car cs) #\%) (not escaped)) (loop (cdr cs) #f #t out)]
          [else (loop (cdr cs) (and (char=? (car cs) #\\) (not escaped)) #f (cons (car cs) out))])))

(define (master-text? text)
  (define t (uncommented text))
  (if (or (string-search "\\documentclass" t) (string-search "\\begin{document}" t)) #t #f))

;; The name after a \input, \include or \subfile at AT of TEXT.
(define (included-name text at)
  (let* ([rest (string-trim-left (substring text at))]
         [rest (if (string-prefix? rest "{") (substring rest 1) rest)]
         [name (let take ([i 0])
                 (if (or (= i (string-length rest)) (member (string-ref rest i) '(#\} #\space #\newline)))
                     (substring rest 0 i)
                     (take (1+ i))))])
    (if (string-suffix? name ".tex") (substring name 0 (- (string-length name) 4)) name)))

;; Whether TEXT includes the file whose name without .tex is STEM.
(define (includes? text stem)
  (define t (uncommented text))
  (seq-some
   (lambda (command)
     (let loop ([from 0])
       (define at (string-search command t from))
       (and at
            (let ([name (included-name t (+ at (string-length command)))])
              (or (equal? name stem) (equal? (last (split-string name "/")) stem)
                  (loop (1+ at)))))))
   '("\\input" "\\include" "\\subfile")))

;; TEXT's first N lines.
(define (first-lines text n)
  (let loop ([from 0] [k 0] [out '()])
    (define nl (and (< k n) (string-search "\n" text from)))
    (cond [(>= k n) (reverse out)]
          [nl (loop (1+ nl) (1+ k) (cons (substring text from nl) out))]
          [(< from (string-length text)) (reverse (cons (substring text from) out))]
          [else (reverse out)])))

;; What a `% !TEX root = NAME` comment in TEXT's first 50 lines names.
(define (tex-root text)
  (define (after prefix s)
    (and s (string-prefix? s prefix) (string-trim-left (substring s (string-length prefix)))))
  (seq-some
   (lambda (line)
     (let* ([rest (after "!TEX" (after "%" (string-trim-left line)))]
            [rest (and rest (or (after "root" rest) (after "TS-root" rest)))]
            [rest (and rest (after "=" rest))]
            [rest (and rest (string-trim rest))])
       (and rest (not (string-empty-p rest)) rest)))
   (first-lines text 50)))

;; What the buffer says of its master: 'this, a name, or #f (R10 1 and 2).
(define (declared text)
  (define local (assoc 'TeX-master (reverse (file-local-variables-alist))))
  (cond [(and local (eq? (cdr local) #t)) 'this]
        [(and local (string? (cdr local)) (not (string-empty-p (cdr local)))) (cdr local)]
        [else (tex-root text)]))

(define (tex-files dir)
  (seq-take (or (ignore-errors (directory-files dir t "\\.tex\\'")) nil) scan-files-max))
(define (file-head path)
  (ignore-errors
    (with-temp-buffer
      (insert-file-contents path nil 0 scan-chars-max)
      (buffer-string))))
(define (file-there? path)
  (if (member (file-name-nondirectory path)
              (or (ignore-errors (directory-files (file-name-directory path))) nil))
      #t #f))
(define (shown name)
  (define clean (replace-regexp-in-string "[[:cntrl:]]" "" name))
  (if (> (string-length clean) 200) (substring clean 0 200) clean))

;; The master of FILE, whose text is TEXT, within ROOT (a directory name) (R10 to R12).
(define (find-master file text root)
  (define dir (file-name-directory file))
  (define said (declared text))
  (cond
    [(eq? said 'this) file]
    [said
     (let* ([path (expand-file-name said dir)]
            [path (if (file-name-extension path) path (concat path ".tex"))])
       (cond [(not (string-prefix? path root))
              (user-error "TeX-master \"%s\" is outside the project; not built" (shown said))]
             [(not (equal? (file-name-extension path) "tex"))
              (user-error "TeX-master \"%s\" is not a .tex file" (shown said))]
             [else path]))]
    [(master-text? text) file]
    [else
     (define stem (file-name-sans-extension (file-name-nondirectory file)))
     (define up (file-name-directory (directory-file-name dir)))
     (define dirs (if (and up (string-prefix? up root) (not (equal? up dir))) (list dir up) (list dir)))
     ;; The one that includes it, from its directory then the one above; else the only
     ;; master of its directory; else itself (R11).
     (let loop ([dirs dirs] [first? #t] [only 'none])
       (if (null? dirs)
           (if (string? only) only file)
           (let scan ([candidates (tex-files (car dirs))] [only only])
             (cond
               [(null? candidates) (loop (cdr dirs) #f only)]
               [(equal? (car candidates) file) (scan (cdr candidates) only)]
               [else
                (define head (file-head (car candidates)))
                (cond [(not (and head (master-text? head))) (scan (cdr candidates) only)]
                      [(includes? head stem) (car candidates)]
                      [(not first?) (scan (cdr candidates) only)]
                      [(eq? only 'none) (scan (cdr candidates) (car candidates))]
                      [else (scan (cdr candidates) #f)])]))))]))

;; Where a document's master may be: the buffer's project, else the directory above the
;; file's, for AUCTeX's usual TeX-master: "../main" (R12).
(define (document-root file)
  (define dir (file-name-directory file))
  (or (project-current nil dir)
      (file-name-as-directory (or (file-name-directory (directory-file-name dir)) dir))))

(define (master-of)
  (define file (buffer-file-name))
  (unless file (user-error "This buffer visits no file on this machine"))
  (find-master file (buffer-substring (point-min) (point-max)) (document-root file)))

;; ----- the log ---------------------------------------------------------------------------

;; An issue: (KIND FILE LINE MESSAGE), KIND 'error, 'warning or 'bad-box, FILE absolute or
;; #f, LINE or #f.
(define (issue-kind i) (first i))
(define (issue-file i) (second i))
(define (issue-line i) (third i))
(define (issue-message i) (nth 3 i))

(define (squeeze text)
  (define joined (string-join (split-string text) " "))
  (if (> (string-length joined) message-max)
      (concat (substring joined 0 message-max) "…")
      joined))

;; The digits at the start of TEXT, at most N of them.
(define (digits-at text n)
  (let count ([i 0])
    (if (and (< i (string-length text)) (< i n) (char-numeric? (string-ref text i)))
        (count (1+ i))
        (substring text 0 i))))

;; The number after PREFIX in TEXT, of at most 9 digits.
(define (number-after text prefix)
  (define at (string-search prefix text))
  (and at
       (let ([digits (digits-at (substring text (+ at (string-length prefix))) 9)])
         (and (not (string-empty-p digits)) (string->number digits)))))

;; Whether TOKEN (what follows a `(`) names a file: a path, or a name with an extension of
;; letters.
(define (file-name? token)
  (cond [(or (string-empty-p token) (> (string-length token) 4096)) #f]
        [(or (string-prefix? token "./") (string-prefix? token "../") (string-prefix? token "/")) #t]
        [else
         (let ([dot (let back ([i (1- (string-length token))])
                      (cond [(< i 0) #f] [(char=? (string-ref token i) #\.) i] [else (back (1- i))]))])
           (and dot
                (> dot 0)
                (string-match-p "\\`[A-Za-z]\\{1,8\\}\\'" (substring token (1+ dot)))
                (not (char-numeric? (string-ref token 0)))
                #t))]))

(define line-error-files '(".tex" ".sty" ".cls" ".ltx" ".bbl" ".dtx" ".ins"))

;; FILE:LINE: MESSAGE, as -file-line-error writes an error: (FILE LINE MESSAGE), or #f.
(define (file-line-error line)
  (let loop ([start 0])
    (define colon (string-search ":" line start))
    (and colon
         (let* ([rest (substring line (1+ colon))]
                [digits (digits-at rest 4096)]
                [n (string-length digits)])
           (if (and (> n 0) (string-prefix? (substring rest n) ": "))
               (let ([file (substring line 0 colon)])
                 (and (or (seq-some (lambda (e) (string-suffix? file e)) line-error-files)
                          (string-prefix? file "./") (string-prefix? file "/"))
                      (list file (string->number (digits-at digits 9)) (substring rest (+ n 2)))))
               (loop (1+ colon)))))))

;; Where a warning starts in LINE, or #f.
(define (warning-at line)
  (or (seq-some (lambda (p) (let ([at (string-search p line)]) (and at (substring line at))))
                '("LaTeX Warning: " "LaTeX Font Warning: " "pdfTeX warning"))
      (let ([at (or (string-search "Package " line) (string-search "Class " line))])
        (and at (string-search " Warning: " (substring line at)) (substring line at)))))

;; The issues of the log TEXT, written by a run in DIR on MASTER (R20, R21, R24).
(define (parse-log text dir master)
  (define lines (vconcat (map (lambda (l) (string-trim-right l "\r"))
                              (string-split text "\n" #:trim? #f))))
  (define count (length lines))
  (define seen (make-hash-table :test 'equal))
  (define issues nil)
  (define kept 0)
  (define files nil)
  (define depth 0)
  (define (current) (or (seq-some (lambda (f) f) files) master))
  (define (push! kind file line text)
    (define i (list kind file line text))
    (when (and (< kept issues-max) (not (gethash i seen)))
      (puthash i #t seen)
      (set! kept (1+ kept))
      (set! issues (cons i issues))))
  ;; `(name` opens a file, `)` closes the last.
  (define (follow-files line)
    (let scan ([i 0])
      (when (< i (string-length line))
        (define c (string-ref line i))
        (cond
          [(char=? c #\()
           (define end (let find ([j (1+ i)])
                         (if (or (>= j (string-length line))
                                 (member (string-ref line j) '(#\space #\( #\) #\[ #\{)))
                             j
                             (find (1+ j)))))
           (when (< depth files-depth-max)
             (define token (substring line (1+ i) end))
             (set! files (cons (and (file-name? token) (expand-file-name token dir)) files))
             (set! depth (1+ depth)))
           (scan end)]
          [(char=? c #\))
           (when (pair? files)
             (set! files (cdr files))
             (set! depth (1- depth)))
           (scan (1+ i))]
          [else (scan (1+ i))]))))
  (let loop ([n 0])
    (when (< n count)
      (define line (aref lines n))
      (define fle (file-line-error line))
      (define warning (and (not fle) (warning-at line)))
      (cond
        [fle
         (push! 'error (expand-file-name (first fle) dir) (second fle) (squeeze (third fle)))
         (loop (1+ n))]
        [(string-prefix? line "! ")
         (define l (let find ([m (1+ n)])
                     (cond [(or (>= m count) (> m (+ n 20))) #f]
                           [(string-prefix? (aref lines m) "l.") (number-after (aref lines m) "l.")]
                           [else (find (1+ m))])))
         (push! 'error (current) l (squeeze (substring line 2)))
         (loop (1+ n))]
        [(and warning (not (string-prefix? line "! ")))
         ;; With the lines after it that start `(NAME) `.
         (let more ([m (1+ n)] [text warning])
           (define next (and (< m count) (< (- m n) 20) (aref lines m)))
           (define close (and next (string-prefix? next "(") (string-search ")" next 1)))
           (if (and close (string-prefix? (substring next (1+ close)) " "))
               (more (1+ m) (concat text " " (substring next (1+ close))))
               (begin
                 (push! 'warning (current) (number-after text "on input line ") (squeeze text))
                 (loop m))))]
        [(or (string-prefix? line "Overfull \\") (string-prefix? line "Underfull \\"))
         (push! 'bad-box (current) (or (number-after line "at lines ") (number-after line "at line "))
                (squeeze line))
         (loop (1+ n))]
        [else
         (follow-files line)
         (loop (1+ n))])))
  (reverse issues))

(define (count-of kind issues) (seq-count (lambda (i) (eq? (issue-kind i) kind)) issues))

;; "2 errors, 3 warnings, 1 bad box", or "no errors" and what else there is.
(define (summary issues)
  (define (plural n one many) (format "%d %s" n (if (= n 1) one many)))
  (define errors (count-of 'error issues))
  (define warnings (count-of 'warning issues))
  (define boxes (count-of 'bad-box issues))
  (string-join
   (append (list (if (= errors 0) "no errors" (plural errors "error" "errors")))
           (if (> warnings 0) (list (plural warnings "warning" "warnings")) nil)
           (if (> boxes 0) (list (plural boxes "bad box" "bad boxes")) nil))
   ", "))

;; ----- building --------------------------------------------------------------------------

(define build #f)       ; the running build: (SERIAL MASTER PROGRAM FIRST-PROGRAM VIEW)
(define serial 0)
(define last-master #f) ; the master of the last build, and its issues
(define last-issues nil)

(define document-extensions '("tex" "sty" "cls" "bib" "ltx" "dtx" "bbx" "cbx"))

;; Whether the owner lets documents in DIR run programs (R32, R35): DIR and each listed
;; directory compared where they are, links followed as trust follows them.
(define (shell-escape? dir)
  (define here (file-name-as-directory (file-truename (directory-file-name dir))))
  (seq-some
   (lambda (entry)
     (and (string? entry)
          (or (string-prefix? entry "~/") (file-name-absolute-p entry))
          (string-prefix? (file-name-as-directory (file-truename (directory-file-name entry))) here)))
   shell-escape-directories))

;; The arguments of a build of MASTER (its file name) with PROGRAM (R31): `./` first, so
;; that a name starting with `-` is never an option.
(define (build-args program master escape?)
  (define file (concat "./" master))
  (if (eq? program 'tectonic)
      (append '("-X" "compile" "--synctex" "--keep-logs") (if escape? '("-Z" "shell-escape") nil)
              (list file))
      (append (list (cond [(eq? engine 'xetex) "-pdfxe"] [(eq? engine 'luatex) "-pdflua"] [else "-pdf"])
                    "-synctex=1" "-interaction=nonstopmode" "-file-line-error")
              (if escape? '("-shell-escape") nil)
              (list file))))

(define (timeout)
  (define secs build-timeout)
  (min (if (and (integer? secs) (> secs 0)) secs 600) 86400))

;; TeX-command-master, and with VIEW? TeX-command-run-all (R30, R41).
(define (start-build view?)
  (require-latex-buffer)
  (when build (user-error "A LaTeX build is running (C-c C-k stops it)"))
  (define master (master-of))
  (define dir (file-name-directory master))
  ;; The document's files are saved first, without asking (AUCTeX asks: TeX-save-query).
  (define root (document-root (buffer-file-name)))
  (for-each
   (lambda (b)
     (define f (buffer-file-name (car b)))
     (when (and f (or (string-prefix? f root) (string-prefix? f dir))
                (member (file-name-extension f) document-extensions)
                (buffer-modified-p (car b)))
       (run-command 'save-buffer #:buffer (car b))))
   (buffer-list))
  (unless (file-there? master)
    (user-error "The master file %s is not there" (abbreviate-file-name master)))
  (define name (format "%s" build-program))
  (trusted-or-ask (directory-file-name dir)
                  (format "%s would run the document's TeX and the project's latexmkrc" name)
                  name)
  (set! serial (1+ serial))
  (run-build serial master build-program build-program
             (and view? (list (buffer-file-name) (line-number-at-pos))))
  (message "LaTeX: running %s on %s... (C-c C-l shows its output)"
           name (file-name-nondirectory master)))

(define (run-build n master program first-program view)
  (define dir (file-name-directory master))
  (define file (file-name-nondirectory master))
  (set! build (list n master program first-program view))
  (compilation-start (format "%s" program) (build-args program file (shell-escape? dir))
                     #:name output-buffer #:directory dir #:code-from dir
                     #:timeout (timeout) #:cap output-max #:show? #f
                     #:progress (format "LaTeX: %s %s" program file)
                     #:streams 'output-then-error
                     #:on-exit (lambda (end) (arrived n end))))

(define (read-log path)
  (ignore-errors
    (with-temp-buffer
      (insert-file-contents path nil 0 log-read-max)
      (buffer-string))))

(define (location-of i)
  (define kind (issue-kind i))
  (list (issue-file i) (issue-line i)
        (cond [(eq? kind 'error) 'error] [(eq? kind 'warning) 'warning] [else 'info])
        (format "%s: %s"
                (cond [(eq? kind 'error) "LaTeX error"] [(eq? kind 'warning) "LaTeX warning"] [else "Bad box"])
                (issue-message i))))

;; Build N ended as END says: keep its issues and say how it went (R22).
(define (arrived n end)
  (when (and build (= (first build) n))
    (define master (second build))
    (define program (third build))
    (define first-program (nth 3 build))
    (define view (nth 4 build))
    (cond
      ;; latexmk is not found: tectonic instead (R31).
      [(and (plist-get end ':not-found) (eq? program 'latexmk))
       (run-build n master 'tectonic first-program view)]
      [else
       (set! build #f)
       (ended master program first-program view end)])))

(define (ended master program first-program view end)
  (define dir (file-name-directory master))
  (define log-name (concat (file-name-sans-extension (file-name-nondirectory master)) ".log"))
  (define log (and (not (plist-get end ':failed)) (read-log (concat dir log-name))))
  (define issues (if log (parse-log log dir master) nil))
  (define code (plist-get end ':code))
  (define errors (count-of 'error issues))
  (define exit (if (integer? code) (format "exit %d" code) "killed"))
  (set! last-master master)
  (set! last-issues issues)
  ;; The next-error position starts again.
  (next-error-set-locations (map location-of issues))
  (define said
           (cond
             [(plist-get end ':failed)
              (format "LaTeX: cannot run %s: %s" first-program
                      (if (plist-get end ':not-found)
                          (format "%s is not installed here or in the project's environment; set edom-latex-build-program, or give the project TeX (direnv)" first-program)
                          (plist-get end ':failed)))]
             [(plist-get end ':timed-out)
              (format "LaTeX: %s was stopped after %d s (edom-latex-build-timeout)" program (timeout))]
             [(plist-get end ':cancelled) (format "LaTeX: %s was stopped" program)]
             [(not log) (format "LaTeX: %s ended (%s) and wrote no %s; C-c C-l shows its output" program exit log-name)]
             [(> errors 0) (format "LaTeX: %s (C-c ` visits the first)" (summary issues))]
             [(not (equal? code 0)) (format "LaTeX: %s failed (%s), %s; C-c C-l shows its output" program exit (summary issues))]
             [else (format "LaTeX: done, %s" (summary issues))]))
  (when (buffer-named errors-buffer) (overview))
  ;; The PDF first, then what the build said: unless showing it failed, which says why.
  (define viewed
    (or (not (and view (equal? code 0) (= errors 0)))
        (condition-case e
            (begin (view-pdf master (first view) (second view) #t) #t)
          (error (message "%s" (error-message-string e)) #f))))
  (when viewed (message "%s" said)))

(define (buffer-named name)
  (seq-some (lambda (b) (and (equal? (cdr b) name) (car b))) (buffer-list)))

;; ----- the errors ------------------------------------------------------------------------

(define-derived-mode TeX-error-overview-mode compilation-mode "TeX errors"
  "The mode of *TeX errors*: the last build's errors, warnings and bad boxes; RET visits the
one on the line.")

;; *TeX errors*, written again: a line each issue, in the log's order (R25). Its id.
(define (overview)
  (unless last-master (user-error "No LaTeX build has run"))
  (define dir (file-name-directory last-master))
  (define (line-of i n)
    (define f (issue-file i))
    (define kind (issue-kind i))
    (list (format "%s:%s: %s: %s"
                  (cond [(not f) ""] [(string-prefix? f dir) (substring f (string-length dir))] [else f])
                  (or (issue-line i) "")
                  (cond [(eq? kind 'error) "error"] [(eq? kind 'warning) "warning"] [else "bad box"])
                  (issue-message i))
          n))
  (next-error-list-buffer
   errors-buffer 'TeX-error-overview-mode
   (if (null? last-issues)
       (list (list "No errors, warnings or bad boxes." nil))
       (map line-of last-issues (number-sequence 0 (1- (length last-issues)))))))

(define (next-error backward?)
  (unless (next-error-locations-p) (user-error "No LaTeX build has run"))
  (unless (integer? (next-error-next-location backward?)) (user-error "No more errors")))

;; ----- viewing ---------------------------------------------------------------------------

;; Show MASTER's PDF beside, its cursor on what line LINE of FILE made (R40, R41).
(define (view-pdf master file line rebuilt?)
  (define pdf (concat (file-name-sans-extension master) ".pdf"))
  (unless (file-there? pdf) (user-error "%s is not there: C-c C-c builds it" (abbreviate-file-name pdf)))
  (define open (get-file-buffer pdf))
  (define b (find-file-noselect pdf))
  (unless (with-current-buffer b (derived-mode-p 'pdf-view-mode))
    (user-error "%s is not shown as a PDF" (abbreviate-file-name pdf)))
  ;; What the build wrote, now, rather than when the watcher next looks.
  (when (and rebuilt? open) (run-command 'revert-buffer #:buffer b))
  (display-buffer b)
  ;; Without a SyncTeX file the PDF is shown where it was.
  (condition-case e (pdf-sync-forward b file line)
    (error (message "%s" (error-message-string e)))))

(define (view)
  (require-latex-buffer)
  (define master (master-of))
  (view-pdf master (or (buffer-file-name) master) (line-number-at-pos) #f))

;; ----- commands --------------------------------------------------------------------------

(define-command TeX-command-master #:effect external
  "Build the document of the buffer: save its files, then run latexmk (or tectonic) on its
master file in the project's environment, and say how it went."
  (start-build #f))
(define-command TeX-command-run-all #:effect external
  "Build the document of the buffer, then show its PDF at point (TeX-view) if the build made
one without errors."
  (start-build #t))
(define-command TeX-view #:effect local
  "Show the document's PDF in edom's PDF viewer in another window, its cursor on the place
point's line made (SyncTeX)."
  (view))
(define-command pdf-sync-forward-search #:effect local
  "Put the cursor of the document's PDF on the place point's line made (SyncTeX), showing the
PDF in another window."
  (view))
(define-command TeX-kill-job #:effect local
  "Stop the LaTeX build that runs."
  (unless build (user-error "No LaTeX build is running"))
  (compilation-kill output-buffer))
(define-command TeX-next-error #:effect local
  "Visit the next error of the last build at its line (its warnings and bad boxes when it had
no errors)."
  (next-error #f))
(define-command TeX-previous-error #:effect local
  "Visit the error of the last build before the one visited last."
  (next-error #t))
(define-command TeX-recenter-output-buffer #:effect local
  "Show what the last build printed, in another window."
  (display-buffer (compilation-show output-buffer)))
(define-command TeX-error-overview #:effect local
  "List the last build's errors, warnings and bad boxes in *TeX errors*, in another window;
RET on one visits it."
  (pop-to-buffer (overview)))
(define-command TeX-error-overview-goto-source #:effect local
  "Visit the error, warning or bad box on this line of *TeX errors*."
  (run-command 'compile-goto-error))

(define-keys LaTeX-mode-map
  "C-c C-c" TeX-command-master
  "C-c C-a" TeX-command-run-all
  "C-c C-v" TeX-view
  "C-c C-g" pdf-sync-forward-search
  "C-c C-k" TeX-kill-job
  "C-c `" TeX-next-error
  "C-c C-l" TeX-recenter-output-buffer)

;; ----- functions (R60 to R62) ------------------------------------------------------------

;; The master, for function WHO, whose arguments from FIRST on are not taken.
(define (master-for who first more)
  (let check ([more more] [n first])
    (when (pair? more)
      (when (car more) (user-error "%s: argument %d is not supported here" who n))
      (check (cdr more) (1+ n))))
  (require-latex-buffer)
  (master-of))

(define-function (TeX-master-file &optional extension nondir &rest more)
  #:effect pure
  "The master file of the current buffer's document, as an absolute name without its
extension. EXTENSION, a string, is added after a dot; t adds tex. NONDIR non-nil leaves out
the directory. AUCTeX's ASK is not taken."
  (define base (file-name-sans-extension (master-for "TeX-master-file" 3 more)))
  (define name (if nondir (file-name-nondirectory base) base))
  (cond [(string? extension) (concat name "." (string-trim-left extension "\\.+"))]
        [(eq? extension #t) (concat name ".tex")]
        [extension (user-error "TeX-master-file: EXTENSION is a string or t")]
        [else name]))

(define-function (TeX-master-directory &rest more)
  #:effect pure
  "The directory of the current buffer's master file, as an absolute name ending in a slash."
  (file-name-directory (master-for "TeX-master-directory" 1 more)))
