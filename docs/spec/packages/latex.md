# The latex package

The package `edom-latex` builds LaTeX documents and shows their PDFs in edom's PDF viewer, as
AUCTeX with auctex-latexmk and pdf-tools do in Emacs, under their command names (TEX-0001 to
TEX-0004, edom's `docs/design/decisions/tex.md`). Written with the code, 2026-11-25. Since
2026-11-30 it is a package of edom's control Lisp, `edom-latex.rkt`, about 600 lines over the
core's shared machinery (edom decision 0191, step 12 of edom's package model): its rules are
those the Rust crate it replaced was held to, carried over, and its tests drive it through
edom's core and real Racket runtime (`tests/`).

## 1. Scope

In scope: the keys of LaTeX buffers; finding a document's master file; running the build
(latexmk or tectonic) through the process choke point, under trust, with a time budget and
cancellation; the build's output; reading its log into errors, warnings and bad boxes;
visiting them; showing the PDF beside the source and putting its cursor at point's line
(forward search).

Not in scope: PDF buffers themselves, their reloading when the build rewrites the PDF, and
SyncTeX's backward and forward search (`spec/web/pdf.md` R121 to R128, the core's); the
LaTeX major mode, its highlighting and evil-tex's objects (`latex-mode`, the core's,
`spec/engine/syntax.md`, `spec/input/evil.md`); a project's environment (`spec/packages/envrc.md`);
trust (`spec/security/grants-trust.md`); a continuous build (latexmk `-pvc` in a terminal
does it, and the PDF follows its file by itself, R121 of the PDF spec).

## 2. Terms

- **LaTeX buffer**: a buffer whose major mode is `latex-mode` or derives from it.
- **Master**: the file TeX is run on for a buffer's document (R10, R11).
- **Build**: one run of the build program on a master, in the master's directory.
- **Issue**: an error, a warning or a bad box read from a build's log (R20, R21).
- **Project root**: the buffer's project (`Ed::buffer_project_dir`: the nearest directory up
  from its file with `.jj`, `.git` or another project marker), else the directory above
  the file's (so AUCTeX's usual `TeX-master: "../main"` works outside a repository). Saving
  (R30) uses `Ed::project_root` instead.

## 3. Interface

Manifest (`define-package`, read by the core as text before the file runs, edom decision
0187): `edom-latex`, version 0.2, depends on nothing; powers `(process "latexmk")`,
`(process "tectonic")` and `files` (it asks for each directory it reads or writes: the
owner answers, as for any guarded package); exports its commands (stubs until it loads);
provides the features `tex` and `latex` (edom's design §8.7), mapping AUCTeX's `TeX-engine`
onto `edom-latex-engine` (R63). It is declared with `use-package` (`(use-package edom-latex
#:source "PATH-OR-URL")`), trusted by the owner and loaded at once, in a sandboxed runtime of
its own (it has powers: spec/security/principals.md R73).

Keys: the minor mode `edom-latex-mode` (no lighter), on in a buffer exactly while it is a
LaTeX buffer (R1); its keymap is AUCTeX's `LaTeX-mode-map`, above the major mode's keymap,
with a part per evil state (`LaTeX-mode-map/normal`, empty: for the owner's keys) and the
localleader's (`(localleader LaTeX-mode-map KEY COMMAND)`). `TeX-error-overview-mode` derives
from the core's `compilation-mode`, whose `RET` (`compile-goto-error`) visits the line's
issue.

| Command | Effect | Keys (layer `latex` unless said) | Contract |
|---|---|---|---|
| `TeX-command-master` | `external` | `C-c C-c` | Builds the buffer's document (R30 to R33). |
| `TeX-command-run-all` | `external` | `C-c C-a` | Builds it, then `TeX-view` when the build made a PDF without errors (R41). |
| `TeX-view` | `local` | `C-c C-v` | Shows the PDF beside, its cursor at point's line (R40). |
| `pdf-sync-forward-search` | `local` | `C-c C-g` | The same as `TeX-view` (pdf-tools' name and pdf-sync's key). |
| `TeX-kill-job` | `local` | `C-c C-k` | Stops the build (R33). |
| `TeX-next-error` | `local` | `` C-c ` `` | Visits the next error (R23). |
| `TeX-previous-error` | `local` | none | Visits the error before (R23). |
| `TeX-recenter-output-buffer` | `local` | `C-c C-l` | Shows `*TeX output*` in another window (R34). |
| `TeX-error-overview` | `local` | none | Lists the issues in `*TeX errors*` (R25). |
| `TeX-error-overview-goto-source` | `local` | none (`RET` is `compilation-mode`'s `compile-goto-error`, which does the same) | Visits the issue of the line (R25). |

Settings (only the owner's value and the package's own code set them, as any package's;
the package sets none of them):

| Setting | Kind | Default | Contract |
|---|---|---|---|
| `edom-latex-build-program` | `latexmk`, `tectonic` | `latexmk` | What builds (R31). |
| `edom-latex-engine` | `default`, `xetex`, `luatex` | `default` | latexmk's engine; AUCTeX's `TeX-engine` is another name of it (R31, R63). |
| `edom-latex-shell-escape-directories` | list of paths | `()` | Where `-shell-escape` is passed (R32). |
| `edom-latex-build-timeout` | integer (seconds) | `600` | A build's time budget (R33). |

The Rust crate's settings were `edom-latex-...` too, and its former names `latex-...` worked
for one version (edom decision 0182): that version was this one's, so they are gone. AUCTeX's
name differs for one setting, the engine: `TeX-engine` names it, as the manifest maps it.

Buffers: `*TeX output*` (read-only, fundamental: the core's process buffer of the build) and
`*TeX errors*` (`TeX-error-overview-mode`, from `compilation-mode`, "TeX errors" on the mode
line).

Hooks heard: `after-change-major-mode-hook` (R1), `after-load-functions` (the LaTeX buffers
there were when it loaded, R1), `compilation-handle-exit` (its build's end, through
`compilation-start`). The control Lisp's library it uses (edom's
spec/lisp/control-library.md §3.26): `compilation-start`, `compilation-kill`,
`compilation-show`; `next-error-set-locations`, `next-error-locations-p`,
`next-error-next-location`, `next-error-list-buffer`; `file-local-variables-alist`
(`hack-local-variables`); `buffer-file-name`, `buffer-modified-p`, `get-file-buffer`,
`find-file-noselect`, `file-truename`, `project-current`; `trusted-or-ask`;
`display-buffer`, `pop-to-buffer`, `pdf-sync-forward`; the commands `save-buffer`,
`revert-buffer` and `compile-goto-error`.

Functions of the registry (edom decision 0184), by AUCTeX's names: `TeX-master-file`,
`TeX-master-directory` (R60 to R62), defined with `define-function`.

### AUCTeX's options and hooks

The audit of step 11 of edom's package model (2026-11-30): AUCTeX's user options and hooks
(features `tex` and `latex`, as its manual and docstrings describe them), families in one
row, and what this package does about each. **Provided** names edom's equivalent (an
upstream name the manifest maps is an alias of it, edom design §8.7); **hard-coded** says
what the package does instead, on purpose; **out** says why there is nothing. The port to
the control Lisp (step 12) takes AUCTeX's names for its settings where they differ.

| Option or hook | Status | What edom does, or why not |
|---|---|---|
| `TeX-engine` | provided | `edom-latex-engine` (R31), mapped by the manifest's `#:provides` (R63) |
| `TeX-master` | provided | read from the file's local variables and `% !TeX root` (R10); the global default `t` is R11's search |
| `TeX-mode-hook`, `LaTeX-mode-hook` | provided | the core's `latex-mode-hook`, run for its `latex-mode` (`run-mode-hooks`); the major mode is the core's, so the upstream names are not this package's to alias |
| `TeX-one-master` | hard-coded | a file with `\documentclass` or `\begin{document}` is a master (R11) |
| `TeX-command-list`, `TeX-command-default`, `LaTeX-command`, `TeX-command-extra-options` | hard-coded | one build, latexmk's or tectonic's command line (R31); `edom-latex-build-program` chooses the program |
| `TeX-PDF-mode`, `TeX-DVI-via-PDFTeX` | hard-coded | always a PDF |
| `TeX-source-correlate-mode`, `TeX-source-correlate-method`, `TeX-source-correlate-start-server` | hard-coded | always SyncTeX (`-synctex=1`); edom's PDF view does the forward search (R40) |
| `TeX-view-program-selection`, `TeX-view-program-list` | hard-coded | the PDF in edom's own PDF buffer, beside (R40) |
| `TeX-file-line-error`, `TeX-interactive-mode` | hard-coded | `-file-line-error` and `-interaction=nonstopmode` (R31) |
| `TeX-output-dir` | hard-coded | the log and the PDF beside the master (R20; section 10) |
| `TeX-process-asynchronous` | hard-coded | a build always runs in the background with a progress reporter, its end heard by a function of its own (R33) |
| `TeX-save-query` | hard-coded | the buffers are saved without asking (R30; section 10) |
| `TeX-show-compilation` | hard-coded | `*TeX output*` is shown by `C-c C-l` only (R34) |
| `TeX-error-overview-open-after-TeX-run` | hard-coded | nil: `TeX-error-overview` opens it (R25) |
| `TeX-debug-bad-boxes`, `TeX-debug-warnings` | hard-coded | warnings and bad boxes are always read and listed (R21, R25) |
| `TeX-parse-self`, `TeX-auto-save`, `TeX-auto-local`, `TeX-auto-private`, `TeX-style-path`, `TeX-update-style-hook` | out | no style files are parsed or run |
| `TeX-electric-sub-and-superscript`, `TeX-electric-math`, `TeX-electric-escape`, `LaTeX-electric-left-right-brace` | out | no electric insertion in this package (the core's evil-tex gives its text objects) |
| `LaTeX-indent-level`, `LaTeX-item-indent`, `TeX-brace-indent-level`, `LaTeX-indent-environment-list` | out | indentation is the core's `latex-mode`'s, not this package's |
| `TeX-insert-braces`, `TeX-insert-macro-default-style`, `LaTeX-default-environment`, `LaTeX-default-style`, `LaTeX-default-options`, `LaTeX-section-hook`, `LaTeX-section-label` | out | no commands that insert macros, environments or sections |
| `TeX-fold-*` | out | no folding |
| `font-latex-*` | out | highlighting is the core's tree-sitter grammar |
| `TeX-clean-confirm`, `LaTeX-clean-intermediate-suffixes` | out | no `TeX-clean` |
| `TeX-region` | out | no commands on a region |
| `TeX-after-compilation-finished-functions` | out | the package runs no hook when a build ends; one is a feature not built |

Totals: 3 provided, 12 hard-coded, 9 out (rows; the functions of R60 to R62 besides).

## 4. Behaviour

### Buffers and keys

- **R1.** `edom-latex-mode`, whose keymap is `LaTeX-mode-map`, MUST be on in a buffer
  exactly while it is a LaTeX buffer: turned on when a buffer turns to such a mode
  (`after-change-major-mode-hook`) or is one when the package has loaded
  (`after-load-functions`), off when it turns to another mode; the package disabled, its
  mode and keymap go with it. `LaTeX-mode-map` binds nothing under `SPC`, and no key of the
  package is `C-c` followed by a letter (keymaps R42).
- **R2.** Every command but `TeX-kill-job`, `TeX-next-error`, `TeX-previous-error`,
  `TeX-recenter-output-buffer`, `TeX-error-overview` and `TeX-error-overview-goto-source`
  MUST fail with the `user-error` "This is not a LaTeX buffer" in a buffer that is not one.

### The master

- **R10.** The master of a buffer visiting FILE (with text TEXT) MUST be, first of these
  that applies:
  1. what TEXT's local variables say: the last `Local Variables:` block within TEXT's last
     3000 characters, its lines read after the block's prefix up to `End:`; `TeX-master:
     t` is FILE; `TeX-master: "NAME"` is NAME relative to FILE's directory, `.tex` added
     when NAME has no extension; any other value says nothing;
  2. a `% !TEX root = NAME` (or `!TEX TS-root`) comment in TEXT's first 50 lines, NAME as
     in 1;
  3. FILE, when TEXT has `\documentclass` or `\begin{document}` outside a comment.
- **R11.** Otherwise: the first `.tex` file (by name) of FILE's directory, then of the one
  above it while that is within the project root, that has `\documentclass` or
  `\begin{document}` and names FILE in an `\input`, `\include` or `\subfile` (its name
  without `.tex`, or its last path segment); else the only such master file of FILE's
  directory; else FILE. At most 50 `.tex` files of a directory are looked at, and 64 Ki
  characters of each, read by the package's runtime (through the files the owner granted
  it), never on the editor's thread.
- **R12.** A master named by a file (R10 1 and 2) MUST be within the project root and end
  in `.tex`; otherwise the command fails with the `user-error` `TeX-master "NAME" is outside
  the project; not built` or `TeX-master "NAME" is not a .tex file`, NAME cleaned of
  control characters and cut at 200 characters.
- **R13.** A buffer that visits no file here (none, or one on a host) fails with the
  `user-error` "This buffer visits no file on this machine".

### Building

- **R30.** `TeX-command-master` MUST, in order:
  1. fail with the `user-error` "A LaTeX build is running (C-c C-k stops it)" while a build
     runs (one at a time, in the whole editor);
  2. find the master (R10 to R13);
  3. save every modified buffer visiting a `.tex`, `.sty`, `.cls`, `.bib`, `.ltx`, `.dtx`,
     `.bbx` or `.cbx` file within the project root or the master's directory, without
     asking (AUCTeX asks; `TeX-save-query` is not offered), stopping at a failed save
     (`save-buffer` as the package: a directory the owner has not let it write is asked
     about, and refused until he says yes);
  4. fail with "The master file NAME is not there" when it is not a file;
  5. require the master's directory to be trusted: `(trusted-or-ask DIR "PROGRAM would run
     the document's TeX and the project's latexmkrc" PROGRAM)`, the question said as the
     package's, and when it is not, fail with the core's untrusted error ("DIR is not
     trusted, so PROGRAM does not run there (M-x trust-directory)"); the owner's yes takes
     effect from the next build;
  6. start the build program (R31) with `compilation-start`, a job of the core's, through
     the process choke point as the principal `edom-latex` (held to its process powers), in
     the master's directory, declared to run code from it, in the project's environment
     (direnv, through envrc), and say "LaTeX: running PROGRAM on NAME... (C-c C-l shows its
     output)". Nothing waits for the program: its end runs a function of the package's.
- **R31.** The build program is `edom-latex-build-program`: `tectonic` runs as `tectonic -X
  compile --synctex --keep-logs [-Z shell-escape] ./MASTER.tex`; `latexmk` as `latexmk
  ENGINE -synctex=1 -interaction=nonstopmode -file-line-error [-shell-escape]
  ./MASTER.tex`, ENGINE being `-pdf`, `-pdfxe` or `-pdflua` for `edom-latex-engine`
  `default`, `xetex` or `luatex`. The master is always passed as `./NAME`, so a name
  starting with `-` is never an option. When latexmk is not found (on the editor's `PATH`
  or in the project's environment), tectonic is run instead, once; when neither is, the
  build says latexmk is not installed (R22).
- **R32.** `-shell-escape` (`-Z shell-escape`) MUST be passed only when the master's
  directory is within one of `edom-latex-shell-escape-directories` (`~/` taken as the
  owner's home directory; relative entries ignored). Nothing a document or the project says (a
  `%&` line, a magic comment, local variables) adds it. TeX's own default (restricted
  `\write18`) holds otherwise.
- **R35.** *Shell escape by where the directory is, not how it is named* (twelfth pass,
  2026-11-28). R32's comparison MUST be of the master's directory and each listed
  directory resolved as trust resolves them ([grants-trust](../security/grants-trust.md#R20),
  links followed as far as the path exists), so that a link inside a listed directory
  (`~/papers/x -> ~/Downloads/y`) does not carry shell escape to the directory it points
  to, and a listed directory reached through a link is still listed.
- **R33.** A build is a progress reporter "LaTeX: PROGRAM NAME". `TeX-kill-job`, `C-g`
  right after the command, `progress-cancel` and a remote `cancel` MUST kill the program;
  so MUST the end of its budget, `edom-latex-build-timeout` seconds (default 600, at most a
  day; 0 or less is the default) after it started. `TeX-kill-job` with no build fails with
  "No LaTeX build is running". Disabling the package kills the build.
- **R34.** What the program prints (standard output as it comes, then standard error up
  to 64 KiB) MUST be kept, its last 1 MiB, and shown in `*TeX output*` while that buffer
  exists; `TeX-recenter-output-buffer` makes it (read-only, in the current workspace) and
  shows it in another window without selecting it.

### The log

- **R20.** When the program ends, `MASTER.log` in the master's directory MUST be read by the
  package's runtime, off the editor's thread, at most 8 Mi characters (what a sandboxed
  runtime is given of a file), as UTF-8 with bad bytes replaced, and its errors found: a line `FILE:LINE: MESSAGE` (FILE ending in `.tex`, `.sty`, `.cls`,
  `.ltx`, `.bbl`, `.dtx`, `.ins`, or starting with `./` or `/`) is an error at LINE of FILE
  (relative to the master's directory); a line `! MESSAGE` is an error at the `l.N` among
  the next 20 lines, of the file open then.
- **R21.** Warnings: a line with `LaTeX Warning: `, `LaTeX Font Warning: `, `pdfTeX
  warning`, or `Package NAME Warning: ` / `Class NAME Warning: `, with the lines after it
  that start `(NAME) ` (at most 19), is a warning at `on input line N` of the file open
  then. A line starting `Overfull \` or `Underfull \` is a bad box at `at lines N` or `at
  line N`. The file open is followed as AUCTeX does: `(` and a file name (a path, or a name
  with an extension of letters) opens one, `)` closes the last; an issue with no file open
  is the master's.
- **R22.** When a build ends the echo area MUST say, first that applies:
  - "LaTeX: cannot run PROGRAM: WHY" when it could not start (not installed: "PROGRAM is
    not installed here or in the project's environment; set edom-latex-build-program, or
    give the project TeX (direnv)", PROGRAM the one named, when tectonic was not found
    either);
  - "LaTeX: PROGRAM was stopped after N s (edom-latex-build-timeout)";
  - "LaTeX: PROGRAM was stopped";
  - "LaTeX: PROGRAM ended (exit N) and wrote no MASTER.log; C-c C-l shows its output";
  - "LaTeX: N errors, … (C-c ` visits the first)" when the log has errors;
  - "LaTeX: PROGRAM failed (exit N), no errors, …; C-c C-l shows its output" when it
    exited with another status than 0;
  - "LaTeX: done, no errors[, N warnings][, N bad boxes]".

  The counts are "N error(s)", "N warning(s)", "N bad box(es)", warnings and bad boxes only
  when there are some. The build's issues replace the last build's as the package's
  location list (`next-error-set-locations`, which the core's `M-g n` goes through too), and
  the next-error position starts again.
- **R23.** `TeX-next-error` MUST visit, after the issue it visited last (the first at
  first), the next error of the last build, or, when it had none, the next issue of any
  kind; `TeX-previous-error` the one before. Visiting opens the issue's file as
  `find-file` does (when it is a file here), puts point at the start of its line, and
  says "LaTeX error: MESSAGE" ("LaTeX warning: …", "Bad box: …"). Past the last (or before
  the first) it fails with the `user-error` "No more errors"; with no build yet, "No LaTeX
  build has run".
- **R24.** Reading a log MUST be bounded: at most 1000 issues are kept (duplicates
  dropped), each message at most 500 characters (whitespace runs made one space, `…` when
  cut), the files open followed at most 1000 deep, line numbers at most 9 digits. No log
  makes the parser panic.
- **R25.** `TeX-error-overview` MUST make `*TeX errors*` (read-only, `TeX-error-overview-mode`,
  in the current workspace, with `next-error-list-buffer`) with one line per issue, in the
  log's order, `FILE:LINE: KIND: MESSAGE` (FILE relative to the master's directory when
  within it, KIND `error`, `warning` or `bad box`), or "No errors, warnings or bad boxes."
  when there are none; show it in another window and select it. `RET` on a line
  (`compilation-mode`'s `compile-goto-error`, and `TeX-error-overview-goto-source`) visits
  its issue (R23) and makes it the one visited last. A build's end refreshes the buffer
  while it exists. With no build yet the command fails with "No LaTeX build has run".

### Viewing

- **R40.** `TeX-view` MUST show `MASTER.pdf` (the master's name with `.pdf`) in a PDF
  buffer: fail with "PATH is not there: C-c C-c builds it" when it is not a file; else
  visit it (`find-file-noselect`: a PDF buffer, `spec/web/pdf.md#R1`), show it in the
  window of the current workspace that shows it, else in another window
  (`display-buffer`), without selecting it; then run the PDF's forward search for point's
  line of the buffer's file (`pdf-sync-forward`, `spec/web/pdf.md#R126`). With no SyncTeX
  file the PDF is shown where it was and the echo area says the forward search's error.
- **R41.** `TeX-command-run-all` MUST build as R30 does and, when the build ended with
  status 0 and no errors, view as R40 does for the line point was on when it was run; a
  PDF buffer already open for that file is reloaded at once (`revert-buffer`,
  `spec/web/pdf.md#R122`) before the forward search, which waits for the new pages.

### Help

- **R50.** `describe-key` in a LaTeX buffer MUST name the package's commands for the keys
  of §3, in every evil state, and `SPC` MUST stay the leader's.

### Functions (audit, 2026-11-30)

- **R60.** `TeX-master-file` MUST give the master of the current buffer (R10 to R12) as an
  absolute name without its extension; with a first argument (EXTENSION) that is a string,
  that extension after a dot; with `t`, `.tex`; with a second (NONDIR) non-nil, the file's
  name without its directory.
- **R61.** `TeX-master-directory` MUST give the master's directory, absolute, with a
  trailing `/`.
- **R62.** Both MUST fail as R2 and R13 say outside a LaTeX buffer or one that visits no file
  here, as R12 for a master refused, and with "NAME: argument N is not supported here" for
  an argument they do not take (`TeX-master-file`'s ASK, any of `TeX-master-directory`'s)
  given non-nil. They change nothing (`pure`).
- **R63.** While the package holds `tex`, `TeX-engine` MUST be an alias of
  `edom-latex-engine`: its manifest's `#:provides` maps it (edom's packages-system
  packages.md R120).

## 5. State and persistence

In the package's runtime: the running build (its serial, master, program and what to view
after), the last build's master and issues. In the core: the build's run and its output
(the last 1 Mi characters), the package's location list (the issue visited last among it),
`*TeX errors*`' lines and their issues, `edom-latex-mode` per buffer. Nothing is written to
disk by the package; the build writes the project's files (`.pdf`, `.log`, `.aux`,
`.synctex.gz`, ...).

## 6. Errors

`user-error` (the package's errors were `latex-error` while it was Rust): "This is not a
LaTeX buffer" (R2); "This buffer visits no file on this machine" (R13); `TeX-master "NAME"
is outside the project; not built`, `TeX-master "NAME" is not a .tex file` (R12); "A LaTeX
build is running (C-c C-k stops it)", "The master file NAME is not there" (R30); "No LaTeX
build is running" (R33); "No more errors", "No LaTeX build has run" (R23); "PATH is not
there: C-c C-c builds it", "PATH is not shown as a PDF" (R40); "NAME: argument N is not
supported here", "TeX-master-file: EXTENSION is a string or t" (R62). The core's
`not-trusted` error (R30); `next-error`'s "No error on this line", "No such error" (R25);
`compilation-start`'s errors (a run another principal holds). Echo-area messages: R22,
R23, the forward search's (`spec/web/pdf.md` §6).

## 7. Security

- **Principal.** The package is a guarded package, `edom-latex`, in a sandboxed runtime of
  its own; it runs only `latexmk` and `tectonic` (its process powers, given with the owner's
  trust), reads and writes only the directories the owner lets it (its `files` power: asked
  per directory), and runs only the commands any guarded package may and those of the
  control Lisp's library, which hold it to its own runs, lists and buffers. When another
  guarded package or remote control runs its command, that principal's grants are needed
  too (`spec/security/principals.md`). `edom-latex-build-program` names one of the two, not
  a program of the owner's choosing: a Lisp package's setting never names a program
  (decision 0101).
- **A malicious `.tex` file** (a cloned repository): building it runs its TeX, which can
  read files and, with shell escape, run programs. So a build runs only in a directory the
  owner trusts (R30, the process choke point checks it again, `runs_code_from`), shell
  escape is never passed unless the owner listed the directory (R32), and the file cannot
  ask for it. Its `TeX-master` can name only a `.tex` file within its project (R12), so it
  cannot make edom build another project's file under this project's trust; its file
  name is passed as `./NAME`, never as an option (R31). Finding the master reads at most
  50 files × 64 KiB (R11).
- **A malicious `latexmkrc`** is Perl latexmk runs: covered by the same trust (R30), and
  named in the trust question. `~/.latexmkrc` is the owner's.
- **A malicious log** (written by the project's TeX or a `latexmkrc`): read on the build's
  thread and bounded (R20, R24); its messages are shown as text; a file it names is only
  visited when the owner asks (`TeX-next-error`, `RET`) and only when it is a file here, as
  `find-file` would.
- **A huge log** is read up to 16 MiB; its output up to 1 MiB is kept (R34).
- **A malicious SyncTeX file or a PDF rewritten mid-read**: the PDF spec's (R121, R127,
  R128).
- **A build that never ends** is killed at its budget (R33).

## 8. Performance

Nothing of the package runs on the editor's thread: finding the master (bounded by R11) and
reading and parsing the log (R20, R24) run in the package's runtime, each command and the
build's end an invoke of its own, held to its budget and moved to the background past it.
The editor's thread saves buffers, appends the build's output (at most 1 Mi characters
copied into `*TeX output*` per chunk while it exists) and applies the location list. Not
measured.

## 9. Conformance

Tests are in `tests/latex.rs` unless a path is given; `log::` means `tests/log.rs` and
`master::` `tests/master.rs`. Each drives the package in its sandboxed runtime through
edom's core (`tests/support.rs`): a project on the real file system, a fake latexmk or
tectonic (`MemProcesses`), the real ones when installed.

| Rule | Test |
|---|---|
| R1, R50 | `a_latex_buffer_has_auctex_s_keys_in_every_state`, `a_latex_buffer_visited_before_the_package_loads_gets_its_keys`, `disabling_the_package_stops_its_build_and_its_keys`, `the_guide_s_latex_lines_configure_the_package_and_its_localleader` |
| R10 | `master::local_variables_name_the_master`, `master::a_tex_root_comment_names_the_master`, `a_file_s_tex_master_is_built` |
| R11 | `master::a_documentclass_makes_a_master_and_a_file_finds_its_own`, `master::the_only_master_beside_or_the_file_itself` |
| R12 | `master::a_master_outside_the_project_is_refused` |
| R20 | `log::file_line_errors_name_their_file`, `log::errors_without_a_file_take_the_l_line`, `a_build_runs_latexmk_on_the_master_and_sums_up_its_log` |
| R21 | `log::warnings_and_bad_boxes_are_apart_and_know_their_file` |
| R22 | `a_build_runs_latexmk_on_the_master_and_sums_up_its_log`, `tectonic_builds_when_latexmk_is_not_there`, `kill_job_stops_the_build`, `a_build_past_its_budget_is_stopped`, `a_build_that_writes_no_log_says_so`, `log::errors_without_a_file_take_the_l_line` |
| R23, R25 | `next_error_visits_each_error_at_its_line` |
| R24 | `log::a_hostile_log_is_bounded` |
| R30 | `a_build_runs_latexmk_on_the_master_and_sums_up_its_log`, `an_untrusted_project_is_not_built` |
| R31 | `a_build_runs_latexmk_on_the_master_and_sums_up_its_log`, `tectonic_builds_when_latexmk_is_not_there`, `a_real_build_makes_a_pdf_and_its_synctex_file` (skipped without TeX) |
| R32 | `shell_escape_only_where_the_owner_allows_it` |
| R33 | `kill_job_stops_the_build`, `a_build_past_its_budget_is_stopped`, `disabling_the_package_stops_its_build_and_its_keys` |
| R40, R41 | `run_all_shows_the_pdf_beside_at_point` |
| R35 | `shell_escape_follows_links_as_trust_does` (real directories and links) |
| R60, R61, R62 | `the_master_file_and_directory_are_auctexs_functions` |
| R63 | `tex_engine_is_an_alias_of_the_packages_engine`, `the_guide_s_latex_lines_configure_the_package_and_its_localleader` |

Unchecked: R2; R13; R34's bound; R30 step 4.

### Tests to tag

None.

## 10. Divergences

- **R30 step 3**: AUCTeX asks before saving (`TeX-save-query`, on by default); edom saves
  without asking. The owner's Emacs had the default.
- **R31** Resolved (edom decision 0191): latexmk is tried, and tectonic run only when
  latexmk is not found where the build looks (the editor's `PATH` and the project's
  environment). Was: whether latexmk was installed was asked of the editor's `PATH` only.
- **R20**: an `$out_dir` or `$aux_dir` set in a `latexmkrc` puts the log and the PDF
  elsewhere; the package looks only in the master's directory, and says "wrote no
  MASTER.log". A log is read up to 8 Mi characters (16 MiB while the package was Rust): a
  sandboxed runtime is given at most 8 MiB of a file.
- **R31, settings**: `edom-latex-build-program` is a choice of `latexmk` and `tectonic`,
  where the Rust crate's named any program the owner chose (a `Program` setting): a Lisp
  package runs only the programs of its powers (decision 0101). A TeX elsewhere than on
  `PATH` is the project's environment's (direnv).
- **R30 step 3**: saving needs the owner's yes for the package to write the directory (its
  `files` power), asked once per directory; until then the save, and so the build, is
  refused.
- **R21**: parentheses in the log's text (a message, a box's contents) can mislead which
  file is open, as they mislead AUCTeX; the line is then right and the file the master's
  or another's.
- **R35** Resolved (SEC-0176): `shell_escape_allowed` resolves the master's directory and
  each listed one with `Trust::resolve`. Was (twelfth pass, 2026-11-28; low): `shell_escape_allowed`
  (`src/lib.rs:509-521`) compares the master's directory as named with each
  entry normalized by name only (`fs::normalize`), no link followed, while the trust check
  of R30 resolves links. A link inside a listed directory to a directory the owner also
  trusts runs that directory's documents with `-shell-escape`; a directory not trusted is
  still refused by R30, so the gap needs both a link and trust. Found by reading.

Twelfth pass (2026-11-28), a stranger's project read again: nothing runs before trust
(R30 step 5, the choke point's `runs_code_from`); no document text adds shell escape
(R32); the master is passed as `./NAME` (R31); a `TeX-master` cannot leave the project
(R12, `src/master.rs:152-176`); a hostile log and SyncTeX file are bounded
(R24; [pdf](../web/pdf.md#R127)). A build runs only on `TeX-command-master` or
`TeX-command-run-all`: nothing builds on save or on visiting.

