//! The package against a fake latexmk (a program of `MemProcesses` that writes a PDF, a
//! SyncTeX file and a log, as latexmk does), and against the real latexmk or tectonic when
//! one is installed (skipped, saying so, when none is). Each test drives the Lisp package
//! in its sandboxed runtime through edom's keys, commands and functions.

use edom_latex_tests::*;
use edom_lisp_host::Session;

/// The editor's evil state.
fn state(s: &mut Session, state: edom_core::EvilState) {
    s.editor.evil_set_state(state);
}

// spec: packages/latex#R1, packages/latex#R50
#[test]
fn a_latex_buffer_has_auctex_s_keys_in_every_state() {
    let mut t = Latex::new("keys");
    let main = t.p.join("main.tex");
    t.open(&main);
    for (key, command) in [
        ("C-c C-c", "TeX-command-master"),
        ("C-c C-a", "TeX-command-run-all"),
        ("C-c C-v", "TeX-view"),
        ("C-c C-g", "pdf-sync-forward-search"),
        ("C-c C-k", "TeX-kill-job"),
        ("C-c `", "TeX-next-error"),
        ("C-c C-l", "TeX-recenter-output-buffer"),
    ] {
        assert_eq!(described(&t.s, key).as_deref(), Some(command), "{key}");
    }
    state(&mut t.s, edom_core::EvilState::Insert);
    assert_eq!(
        described(&t.s, "C-c C-c").as_deref(),
        Some("TeX-command-master")
    );
    // SPC is the leader's, never LaTeX's.
    state(&mut t.s, edom_core::EvilState::Normal);
    assert_ne!(
        described(&t.s, "SPC").as_deref(),
        Some("TeX-command-master")
    );
    // Not in another buffer.
    let notes = t.p.join("notes.txt");
    t.open(&notes);
    assert_ne!(
        described(&t.s, "C-c C-c").as_deref(),
        Some("TeX-command-master")
    );
    // A buffer turned to another mode loses them; turned back, it has them again.
    let b = t.open(&main);
    t.s.editor.set_major_mode(b, "text-mode").unwrap();
    t.until("the keys go with latex-mode", move |s| !keys_on(s, b));
    t.s.editor.set_major_mode(b, "latex-mode").unwrap();
    t.until("the keys come with latex-mode", move |s| keys_on(s, b));
}

/// A LaTeX buffer there was before the package loaded gets its keys once it has.
// spec: packages/latex#R1
#[test]
fn a_latex_buffer_visited_before_the_package_loads_gets_its_keys() {
    let dir = TempDir::new("latex-before");
    let p = dir.path().join("p");
    std::fs::create_dir_all(p.join(".git")).unwrap();
    std::fs::write(p.join("main.tex"), MAIN).unwrap();
    let main = p.join("main.tex");
    let mut t = Latex::in_dir(
        dir,
        p,
        Options {
            visited_first: vec![main.clone()],
            ..Options::default()
        },
    );
    let b = t.s.editor.find_buffer("main.tex").unwrap();
    t.until("the keys of a buffer visited first", move |s| keys_on(s, b));
    t.s.editor.switch_to_buffer(b).unwrap();
    assert_eq!(
        described(&t.s, "C-c C-c").as_deref(),
        Some("TeX-command-master")
    );
}

// spec: packages/latex#R30, packages/latex#R31, packages/latex#R20, packages/latex#R22
#[test]
fn a_build_runs_latexmk_on_the_master_and_sums_up_its_log() {
    let mut t = Latex::new("build");
    let b = t.open(t.p.join("chapter.tex"));
    // An unsaved change is saved before the build.
    t.keys("i");
    t.keys("X");
    t.keys("ESC");
    assert!(t.s.editor.buffer(b).unwrap().is_modified());
    t.build("LaTeX: 2 errors");
    assert_eq!(
        t.message(),
        "LaTeX: 2 errors, 3 warnings, 2 bad boxes (C-c ` visits the first)"
    );
    assert!(std::fs::read_to_string(t.p.join("chapter.tex"))
        .unwrap()
        .starts_with("XA chapter"));
    let spawned = t.processes.spawned();
    assert_eq!(spawned.len(), 1);
    assert_eq!(spawned[0].program, "latexmk");
    assert_eq!(
        spawned[0].args,
        [
            "-pdf",
            "-synctex=1",
            "-interaction=nonstopmode",
            "-file-line-error",
            "./main.tex"
        ]
    );
    assert_eq!(spawned[0].dir.as_deref(), Some(t.p.as_path()));
    assert_eq!(spawned[0].code_from.as_deref(), Some(t.p.as_path()));
    // What it printed is in *TeX output*.
    t.keys("C-c C-l");
    assert!(t.text_of(OUTPUT_BUFFER).contains("Latexmk: Run number 1"));
}

// spec: packages/latex#R23, packages/latex#R25
#[test]
fn next_error_visits_each_error_at_its_line() {
    let mut t = Latex::new("next-error");
    t.open(t.p.join("main.tex"));
    // With no build yet there is nothing to visit.
    assert_eq!(
        t.run("TeX-next-error").as_deref(),
        Some("No LaTeX build has run")
    );
    t.build("LaTeX: 2 errors");
    t.keys("C-c `");
    let current = t.s.editor.current_buffer();
    assert_eq!(t.s.editor.buffer_name(current), Some("main.tex"));
    let leaf = t.s.editor.buffer(current).unwrap();
    assert_eq!(leaf.line_of(t.s.editor.point()), 6, "line 7");
    assert_eq!(t.message(), "LaTeX error: Undefined control sequence.");
    t.keys("C-c `");
    let current = t.s.editor.current_buffer();
    assert_eq!(t.s.editor.buffer_name(current), Some("chapter.tex"));
    let leaf = t.s.editor.buffer(current).unwrap();
    assert_eq!(leaf.line_of(t.s.editor.point()), 2, "line 3");
    assert_eq!(t.run("TeX-next-error").as_deref(), Some("No more errors"));
    // And back.
    assert_eq!(t.run("TeX-previous-error"), None);
    let current = t.s.editor.current_buffer();
    assert_eq!(t.s.editor.buffer_name(current), Some("main.tex"));
    // The overview lists them all; RET visits one.
    assert_eq!(t.run("TeX-error-overview"), None);
    let list = t.s.editor.find_buffer(ERRORS_BUFFER).unwrap();
    let text = t.text_of(ERRORS_BUFFER);
    assert!(
        text.starts_with("main.tex:7: error: Undefined control sequence.\n"),
        "{text}"
    );
    assert!(text.contains("chapter.tex:5: warning: LaTeX Warning: Citation"));
    assert_eq!(t.s.editor.current_buffer(), list);
    t.keys("j");
    t.keys("RET");
    let current = t.s.editor.current_buffer();
    assert_eq!(t.s.editor.buffer_name(current), Some("chapter.tex"));
}

// spec: packages/latex#R30
#[test]
fn an_untrusted_project_is_not_built() {
    let mut t = Latex::with(
        "untrusted",
        Options {
            trusted: false,
            ..Options::default()
        },
    );
    t.open(t.p.join("main.tex"));
    let error = t.run("TeX-command-master").expect("refused");
    assert_eq!(
        error,
        format!(
            "{} is not trusted, so latexmk does not run there (M-x trust-directory)",
            t.p.display()
        )
    );
    assert!(t.processes.spawned().is_empty());
}

// spec: packages/latex#R32
#[test]
fn shell_escape_only_where_the_owner_allows_it() {
    let mut t = Latex::new("shell-escape");
    t.open(t.p.join("main.tex"));
    t.build("LaTeX: 2 errors");
    assert!(!t.processes.spawned()[0]
        .args
        .iter()
        .any(|a| a.contains("shell")));
    t.s.editor
        .package_set(
            PACKAGE,
            "shell-escape-directories",
            Value::List(vec![Value::Str(t.p.to_string_lossy().into_owned())]),
        )
        .unwrap();
    t.keys("C-c C-c");
    let processes = t.processes.clone();
    t.until("the second build", move |s| {
        processes.spawned().len() == 2
            && s.editor
                .message()
                .is_some_and(|m| m.starts_with("LaTeX: 2 errors"))
    });
    assert!(t.processes.spawned()[1]
        .args
        .contains(&"-shell-escape".to_owned()));
}

/// Shell escape is decided by where the master's directory is, links resolved as trust
/// resolves them: a link inside a listed directory to a trusted one elsewhere does not carry
/// `-shell-escape` there, and a listed directory named through a link still has it
/// (spec/packages/latex.md#R35). Real directories and links in a temporary directory.
// spec: packages/latex#R35
#[test]
fn shell_escape_follows_links_as_trust_does() {
    // One editor a build.
    let build = |listed_is_link: bool| -> Vec<String> {
        let dir = TempDir::new("latex-links");
        let base = dir.path().to_owned();
        let papers = base.join("papers");
        let elsewhere = base.join("downloads/y");
        std::fs::create_dir_all(papers.join(".git")).unwrap();
        std::fs::create_dir_all(elsewhere.join(".git")).unwrap();
        std::fs::write(papers.join("main.tex"), MAIN).unwrap();
        std::fs::write(elsewhere.join("main.tex"), MAIN).unwrap();
        // `papers/x` is a link out of the listed directory; `plink` a link to it.
        std::os::unix::fs::symlink(&elsewhere, papers.join("x")).unwrap();
        std::os::unix::fs::symlink(&papers, base.join("plink")).unwrap();
        let (file, listed) = match listed_is_link {
            false => (papers.join("x/main.tex"), papers.clone()),
            true => (papers.join("main.tex"), base.join("plink")),
        };
        let mut t = Latex::in_dir(
            dir,
            base.clone(),
            Options {
                trusted: true,
                ..Options::default()
            },
        );
        // All of it is trusted: the gap needs a link and trust (R30 refuses the rest).
        t.s.editor.trust_directory(&papers, false).unwrap();
        t.s.editor.trust_directory(&elsewhere, false).unwrap();
        t.s.editor
            .package_set(
                PACKAGE,
                "shell-escape-directories",
                Value::List(vec![Value::Str(listed.to_string_lossy().into_owned())]),
            )
            .unwrap();
        t.open(&file);
        assert_eq!(t.run("TeX-command-master"), None);
        let processes = t.processes.clone();
        t.until("the build", move |_| !processes.spawned().is_empty());
        t.processes.spawned()[0].args.clone()
    };
    let through_link = build(false);
    assert!(
        !through_link.contains(&"-shell-escape".to_owned()),
        "a link out of the listed directory carried shell escape: {through_link:?}"
    );
    let listed_by_link = build(true);
    assert!(
        listed_by_link.contains(&"-shell-escape".to_owned()),
        "a listed directory named through a link lost shell escape: {listed_by_link:?}"
    );
}

// spec: packages/latex#R31, packages/latex#R22
#[test]
fn tectonic_builds_when_latexmk_is_not_there() {
    let mut t = Latex::new("tectonic");
    *t.log.lock().unwrap() = CLEAN_LOG.to_owned();
    t.processes.remove_program("latexmk");
    t.processes.program("tectonic", fake_build(t.log.clone()));
    t.open(t.p.join("main.tex"));
    t.build("LaTeX: done");
    assert_eq!(t.message(), "LaTeX: done, no errors");
    let spawned = t.processes.spawned();
    assert_eq!(spawned.last().unwrap().program, "tectonic");
    assert_eq!(
        spawned.last().unwrap().args,
        ["-X", "compile", "--synctex", "--keep-logs", "./main.tex"]
    );
    // Neither there: latexmk is said to be missing.
    t.processes.remove_program("tectonic");
    t.build("LaTeX: cannot run");
    assert_eq!(
        t.message(),
        "LaTeX: cannot run latexmk: latexmk is not installed here or in the project's \
         environment; set edom-latex-build-program, or give the project TeX (direnv)"
    );
}

// spec: packages/latex#R33, packages/latex#R22
#[test]
fn kill_job_stops_the_build() {
    let mut t = Latex::new("kill");
    t.processes
        .program("latexmk", |_| FakeRun::prints("Running\n").held());
    t.open(t.p.join("main.tex"));
    assert_eq!(
        t.run("TeX-kill-job").as_deref(),
        Some("No LaTeX build is running")
    );
    t.keys("C-c C-c");
    // One build at a time.
    assert_eq!(
        t.run("TeX-command-master").as_deref(),
        Some("A LaTeX build is running (C-c C-k stops it)")
    );
    t.keys("C-c C-k");
    t.until_message("LaTeX: latexmk was stopped");
    assert_eq!(t.processes.kills(), 1);
}

// spec: packages/latex#R33, packages/latex#R22
#[test]
fn a_build_past_its_budget_is_stopped() {
    let mut t = Latex::new("budget");
    t.processes
        .program("latexmk", |_| FakeRun::prints("Running\n").held());
    t.s.editor
        .package_set(PACKAGE, "build-timeout", Value::Int(1))
        .unwrap();
    t.open(t.p.join("main.tex"));
    t.keys("C-c C-c");
    t.until("the budget", |s| {
        s.editor.message()
            == Some("LaTeX: latexmk was stopped after 1 s (edom-latex-build-timeout)")
    });
    assert_eq!(t.processes.kills(), 1);
}

// spec: packages/latex#R10
#[test]
fn a_file_s_tex_master_is_built() {
    let mut t = Latex::new("tex-master");
    std::fs::create_dir_all(t.p.join("parts")).unwrap();
    std::fs::write(
        t.p.join("parts/one.tex"),
        "One.\n\n%%% Local Variables:\n%%% TeX-master: \"../main\"\n%%% End:\n",
    )
    .unwrap();
    t.open(t.p.join("parts/one.tex"));
    t.build("LaTeX: 2 errors");
    let spawned = t.processes.spawned();
    assert_eq!(spawned[0].dir.as_deref(), Some(t.p.as_path()));
    assert_eq!(
        spawned[0].args.last().map(String::as_str),
        Some("./main.tex")
    );
}

// spec: packages/latex#R40, packages/latex#R41, web/pdf#R126
#[test]
fn run_all_shows_the_pdf_beside_at_point() {
    let mut t = Latex::new("run-all");
    *t.log.lock().unwrap() = CLEAN_LOG.to_owned();
    let source = t.open(t.p.join("main.tex"));
    // Without a PDF, TeX-view says how to make one.
    assert_eq!(
        t.run("TeX-view"),
        Some(format!(
            "{} is not there: C-c C-c builds it",
            t.p.join("main.pdf").display()
        ))
    );
    t.keys("C-c C-a");
    t.until("the PDF", |s| s.editor.pdf_buffers().len() == 1);
    let pdf = t.s.editor.pdf_buffers()[0];
    assert!(t.s.editor.is_pdf(pdf));
    // Beside the source, which keeps the selected window.
    t.until("the PDF is shown", move |s| {
        !s.editor.buffer_windows(pdf).is_empty()
    });
    assert_eq!(t.s.editor.current_buffer(), source);
    // The place of point's line waits for the PDF's pages.
    t.until("the place", move |s| {
        s.editor.pdf_info(pdf).is_some_and(|i| i.sync_pending)
    });
    // A second build reloads the PDF already open before the forward search.
    t.keys("C-c C-a");
    t.until_message("LaTeX: done");
    assert_eq!(t.s.editor.pdf_buffers(), vec![pdf]);
}

fn installed(program: &str) -> bool {
    use edom_core::ProcessRunner;
    edom_core::RealProcesses
        .installed(&ProcessCommand::new(program))
        .unwrap_or(false)
}

/// A real build, with the latexmk or tectonic on PATH.
// spec: packages/latex#R31
#[test]
fn a_real_build_makes_a_pdf_and_its_synctex_file() {
    let program = if installed("latexmk") {
        "latexmk"
    } else if installed("tectonic") {
        "tectonic"
    } else {
        edom_test_support::skip("tex", "neither latexmk nor tectonic is on PATH");
        return;
    };
    let dir = TempDir::new("latex-real");
    let p = dir.path().join("p");
    std::fs::create_dir_all(p.join(".git")).unwrap();
    std::fs::write(
        p.join("main.tex"),
        "\\documentclass{article}\n\\begin{document}\nHello, \\LaTeX.\n\\end{document}\n",
    )
    .unwrap();
    let mut t = Latex::in_dir(
        dir,
        p.clone(),
        Options {
            real_programs: true,
            init: format!("(setopt edom-latex-build-program '{program})"),
            ..Options::default()
        },
    );
    t.open(p.join("main.tex"));
    t.keys("C-c C-c");
    let start = std::time::Instant::now();
    while !t.message().starts_with("LaTeX: done") {
        t.settle();
        assert!(
            start.elapsed() < std::time::Duration::from_secs(300),
            "the build: {:?}",
            t.message()
        );
        assert!(
            !t.message().starts_with("LaTeX: cannot") && !t.message().starts_with("LaTeX: 1 error"),
            "{:?}",
            t.message()
        );
    }
    assert!(p.join("main.pdf").exists());
    assert!(p.join("main.synctex.gz").exists());
}

// spec: packages/latex#R60, packages/latex#R61, packages/latex#R62
#[test]
fn the_master_file_and_directory_are_auctexs_functions() {
    let mut t = Latex::new("functions");
    std::fs::create_dir_all(t.p.join("parts")).unwrap();
    std::fs::write(
        t.p.join("parts/one.tex"),
        "One.\n\n%%% Local Variables:\n%%% TeX-master: \"../main\"\n%%% End:\n",
    )
    .unwrap();
    t.open(t.p.join("notes.txt"));
    assert_eq!(
        t.call("TeX-master-file", vec![]),
        Err("This is not a LaTeX buffer".to_owned())
    );
    t.open(t.p.join("parts/one.tex"));
    let p = t.p.display().to_string();
    let str = |s: String| Ok(Value::Str(s));
    assert_eq!(t.call("TeX-master-file", vec![]), str(format!("{p}/main")));
    assert_eq!(
        t.call("TeX-master-file", vec![Value::Str("pdf".into())]),
        str(format!("{p}/main.pdf"))
    );
    assert_eq!(
        t.call(
            "TeX-master-file",
            vec![Value::Bool(true), Value::Bool(true)]
        ),
        str("main.tex".to_owned())
    );
    assert_eq!(t.call("TeX-master-directory", vec![]), str(format!("{p}/")));
    // AUCTeX's ASK is refused, not ignored.
    assert!(t
        .call(
            "TeX-master-file",
            vec![Value::nil(), Value::nil(), Value::Bool(true)]
        )
        .is_err());
    assert!(t
        .call("TeX-master-directory", vec![Value::Bool(true)])
        .is_err());
}

// spec: packages/latex#R63
#[test]
fn tex_engine_is_an_alias_of_the_packages_engine() {
    let mut t = Latex::new("engine");
    t.s.editor
        .package_set("", "TeX-engine", Value::Str("xetex".into()))
        .unwrap();
    assert_eq!(
        t.s.editor.setting::<String>("edom-latex-engine").as_deref(),
        Some("xetex")
    );
    // And the build runs xetex's latexmk.
    t.open(t.p.join("main.tex"));
    t.build("LaTeX: 2 errors");
    assert_eq!(t.processes.spawned()[0].args[0], "-pdfxe");
}

/// Disabling the package stops its build and takes its keys away (R33, R1).
// spec: packages/latex#R33, packages/latex#R1
#[test]
fn disabling_the_package_stops_its_build_and_its_keys() {
    let mut t = Latex::new("disable");
    t.processes
        .program("latexmk", |_| FakeRun::prints("Running\n").held());
    t.open(t.p.join("main.tex"));
    t.keys("C-c C-c");
    let processes = t.processes.clone();
    t.until("the build runs", move |_| processes.running() == 1);
    t.s.editor.package_disable(PACKAGE).unwrap();
    let processes = t.processes.clone();
    t.until("the build is stopped", move |_| processes.kills() == 1);
    assert_ne!(
        described(&t.s, "C-c C-c").as_deref(),
        Some("TeX-command-master")
    );
}

/// The log the package reads is in the master's directory; without one the build says so
/// (R22's "wrote no log").
// spec: packages/latex#R22
#[test]
fn a_build_that_writes_no_log_says_so() {
    let mut t = Latex::new("no-log");
    t.processes
        .program("latexmk", |_| FakeRun::fails(12, "nothing\n"));
    t.open(t.p.join("main.tex"));
    t.build("LaTeX: latexmk ended");
    assert_eq!(
        t.message(),
        "LaTeX: latexmk ended (exit 12) and wrote no main.log; C-c C-l shows its output"
    );
}

/// The guide's lines (edom's docs/guide/03-from-emacs.md, as its fixture holds them) declare
/// the package, set its settings before it loads, and bind its localleader keys once it has
/// (moved here from the distribution's guide tests: they need the package).
// spec: packages/latex#R1, packages/latex#R63
#[test]
fn the_guide_s_latex_lines_configure_the_package_and_its_localleader() {
    let guide = edom_test_support::edom_root().join("tests/integration/fixtures/guide/latex.rkt");
    let mut t = Latex::with(
        "guide",
        Options {
            whole_init: Some(std::fs::read_to_string(guide).unwrap()),
            ..Options::default()
        },
    );
    t.until("its #:config ran", |s| {
        s.editor
            .where_is("TeX-command-master")
            .iter()
            .any(|(layer, _)| layer == "LaTeX-mode-map/localleader")
    });
    let log = t.s.editor.message_log();
    assert!(!log.contains("failed"), "{log}");
    assert_eq!(
        t.s.editor.setting::<String>("edom-latex-engine").as_deref(),
        Some("xetex")
    );
    assert_eq!(
        t.s.editor
            .setting::<Vec<String>>("edom-latex-shell-escape-directories"),
        Some(vec!["~/thesis".to_owned()])
    );
}
