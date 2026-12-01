//! A TeX log as the package reads it (R20 to R24): errors, warnings and bad boxes, each with
//! the file and line it is about, read by the Lisp package from what a fake latexmk wrote
//! and seen as the core's location list of the package.

use std::path::PathBuf;

use edom_latex_tests::*;

/// The issues of the last build whose message starts with `kind` (`LaTeX error`, ...).
fn of(t: &Latex, kind: &str) -> Vec<(Option<PathBuf>, Option<usize>, String)> {
    t.locations()
        .into_iter()
        .filter(|(_, _, m)| m.starts_with(&format!("{kind}: ")))
        .collect()
}

/// Build with `log` as the log, and wait for `summary`.
fn build_with(t: &mut Latex, log: &str, summary: &str) {
    *t.log.lock().unwrap() = log.to_owned();
    t.build(summary);
}

// spec: packages/latex#R20
#[test]
fn file_line_errors_name_their_file() {
    let mut t = Latex::new("log-errors");
    t.open(t.p.join("main.tex"));
    t.build("LaTeX: 2 errors");
    let errors = of(&t, "LaTeX error");
    assert_eq!(errors.len(), 2, "{errors:#?}");
    assert_eq!(errors[0].0.as_deref(), Some(t.p.join("main.tex").as_path()));
    assert_eq!(errors[0].1, Some(7));
    assert_eq!(errors[0].2, "LaTeX error: Undefined control sequence.");
    assert_eq!(
        errors[1].0.as_deref(),
        Some(t.p.join("chapter.tex").as_path())
    );
    assert_eq!(errors[1].1, Some(3));
}

// spec: packages/latex#R21
#[test]
fn warnings_and_bad_boxes_are_apart_and_know_their_file() {
    let mut t = Latex::new("log-warnings");
    t.open(t.p.join("main.tex"));
    t.build("LaTeX: 2 errors");
    let warnings = of(&t, "LaTeX warning");
    assert_eq!(warnings.len(), 3, "{warnings:#?}");
    // A citation in chapter.tex, which was open then.
    assert_eq!(
        warnings[0].0.as_deref(),
        Some(t.p.join("chapter.tex").as_path())
    );
    assert_eq!(warnings[0].1, Some(5));
    assert!(warnings[0].2.contains("Citation `knuth84'"));
    // A package's, over two lines.
    assert!(
        warnings[1]
            .2
            .contains("hyperref Warning: Token not allowed")
            && warnings[1].2.contains("removing `math shift'"),
        "{:?}",
        warnings[1].2
    );
    assert_eq!(warnings[1].1, Some(12));
    assert_eq!(
        warnings[1].0.as_deref(),
        Some(t.p.join("main.tex").as_path())
    );
    let boxes = of(&t, "Bad box");
    assert_eq!(boxes.len(), 2);
    assert_eq!(boxes[0].1, Some(14));
    assert!(boxes[0]
        .2
        .starts_with("Bad box: Overfull \\hbox (12.3pt too wide)"));
    assert_eq!(boxes[1].1, Some(20));
    assert_eq!(
        t.message(),
        "LaTeX: 2 errors, 3 warnings, 2 bad boxes (C-c ` visits the first)"
    );
}

// spec: packages/latex#R20, packages/latex#R22
#[test]
fn errors_without_a_file_take_the_l_line() {
    let mut t = Latex::new("log-l-line");
    t.open(t.p.join("main.tex"));
    build_with(
        &mut t,
        "(./main.tex\n! Undefined control sequence.\nl.9 \\foo\n\n)\n",
        "LaTeX: 1 error",
    );
    assert_eq!(
        t.locations(),
        vec![(
            Some(t.p.join("main.tex")),
            Some(9),
            "LaTeX error: Undefined control sequence.".to_owned()
        )]
    );
    assert_eq!(t.message(), "LaTeX: 1 error (C-c ` visits the first)");
    build_with(&mut t, CLEAN_LOG, "LaTeX: done");
    assert_eq!(t.message(), "LaTeX: done, no errors");
    assert!(t.locations().is_empty());
}

// spec: packages/latex#R24
#[test]
fn a_hostile_log_is_bounded() {
    let mut t = Latex::new("log-bounded");
    t.open(t.p.join("main.tex"));
    // Many errors: at most 1000.
    let mut log = String::new();
    for n in 0..5000 {
        log.push_str(&format!("./main.tex:{n}: Bad thing {n}\n"));
    }
    build_with(&mut t, &log, "LaTeX: 1000 errors");
    assert_eq!(t.locations().len(), 1000);
    // A long message is cut at 500 characters, and says so.
    let long = format!("./main.tex:1: {}\n", "x".repeat(10_000));
    build_with(&mut t, &long, "LaTeX: 1 error");
    let message = &t.locations()[0].2;
    let text = message.strip_prefix("LaTeX error: ").unwrap();
    assert_eq!(text.chars().count(), 500 + 1);
    assert!(text.ends_with('…'));
    // Deep parentheses, a line number past any file's: no failure, one error.
    let deep = format!(
        "{}\n! x\nl.99999999999999999999\n",
        "(a.tex ".repeat(100_000)
    );
    build_with(&mut t, &deep, "LaTeX: 1 error");
    assert_eq!(t.locations().len(), 1);
    assert_eq!(t.locations()[0].1, Some(999_999_999));
    // Odd text is no file; a path and a name with an extension of letters are.
    let names = "(see\n! a\nl.1\n)\n(1.5pt\n! b\nl.2\n)\n(article.cls\n! c\nl.3\n)\n\
                 (./chapter.tex\n! d\nl.4\n)\n";
    build_with(&mut t, names, "LaTeX: 4 errors");
    let files: Vec<PathBuf> = t.locations().into_iter().filter_map(|l| l.0).collect();
    assert_eq!(
        files,
        [
            t.p.join("main.tex"),
            t.p.join("main.tex"),
            t.p.join("article.cls"),
            t.p.join("chapter.tex")
        ]
    );
}
