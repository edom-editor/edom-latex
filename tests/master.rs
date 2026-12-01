//! Which file of a document is its master (R10 to R12), asked of the package as AUCTeX's
//! `TeX-master-file` from a buffer visiting each file: what the file says of itself, a
//! `% !TEX root` comment, a master that includes it, the only master beside it, or itself.

use edom_latex_tests::*;

/// Write `text` to `p/rel`, its directories made.
fn file(t: &Latex, rel: &str, text: &str) {
    let path = t.p.join(rel);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

/// The master of the file at `p/rel`, with its `.tex`, or the error finding it said.
fn master(t: &mut Latex, rel: &str) -> Result<String, String> {
    let path = t.p.join(rel);
    t.open(&path);
    t.call("TeX-master-file", vec![Value::Bool(true)])
        .map(|v| match v {
            Value::Str(s) => s,
            other => panic!("{other:?}"),
        })
}

fn at(t: &Latex, rel: &str) -> Result<String, String> {
    Ok(t.p.join(rel).display().to_string())
}

// spec: packages/latex#R10
#[test]
fn local_variables_name_the_master() {
    let mut t = Latex::new("master-local");
    file(
        &t,
        "ch/one.tex",
        "\\section{One}\n\n%%% Local Variables:\n%%% mode: latex\n%%% TeX-master: \"../main\"\n%%% End:\n",
    );
    assert_eq!(master(&mut t, "ch/one.tex"), at(&t, "main.tex"));
    file(
        &t,
        "t/this.tex",
        "x\n% Local Variables:\n% TeX-master: t\n% End:\n",
    );
    assert_eq!(master(&mut t, "t/this.tex"), at(&t, "t/this.tex"));
    // nil says nothing: no master around, so the file itself.
    file(
        &t,
        "n/nil.tex",
        "% Local Variables:\n% TeX-master: nil\n% End:\n",
    );
    assert_eq!(master(&mut t, "n/nil.tex"), at(&t, "n/nil.tex"));
    // A block earlier than the last 3000 characters is not the file's.
    file(
        &t,
        "e/early.tex",
        &format!(
            "% Local Variables:\n% TeX-master: \"a\"\n% End:\n{}",
            "x".repeat(4000)
        ),
    );
    assert_eq!(master(&mut t, "e/early.tex"), at(&t, "e/early.tex"));
}

// spec: packages/latex#R10
#[test]
fn a_tex_root_comment_names_the_master() {
    let mut t = Latex::new("master-root");
    file(
        &t,
        "ch/a.tex",
        "% !TEX root = ../thesis.tex\n\\chapter{A}\n",
    );
    assert_eq!(master(&mut t, "ch/a.tex"), at(&t, "thesis.tex"));
}

// spec: packages/latex#R11
#[test]
fn a_documentclass_makes_a_master_and_a_file_finds_its_own() {
    let mut t = Latex::new("master-own");
    let main = "\\documentclass{article}\n\\begin{document}\n\\input{chapter}\n\\end{document}\n";
    let other = "\\documentclass{article}\n\\begin{document}\n\\end{document}\n";
    file(&t, "q/main.tex", main);
    file(&t, "q/other.tex", other);
    file(&t, "q/chapter.tex", "Text.\n");
    assert_eq!(master(&mut t, "q/main.tex"), at(&t, "q/main.tex"));
    // Not the only master there, but the one that inputs it.
    assert_eq!(master(&mut t, "q/chapter.tex"), at(&t, "q/main.tex"));
    // From a subdirectory: the master above that includes it.
    file(
        &t,
        "s/book.tex",
        "\\documentclass{book}\n\\include{parts/intro}\n",
    );
    file(&t, "s/parts/intro.tex", "Hi.\n");
    assert_eq!(master(&mut t, "s/parts/intro.tex"), at(&t, "s/book.tex"));
    // A commented-out \documentclass is not one; an escaped % is no comment.
    file(&t, "r/c.tex", "% \\documentclass{article}\n");
    file(&t, "r/x.tex", "x\n");
    assert_eq!(master(&mut t, "r/x.tex"), at(&t, "r/x.tex"));
    file(&t, "r2/m.tex", "50\\% off\n\\documentclass{article}\n");
    file(&t, "r2/y.tex", "y\n");
    assert_eq!(master(&mut t, "r2/y.tex"), at(&t, "r2/m.tex"));
}

// spec: packages/latex#R11
#[test]
fn the_only_master_beside_or_the_file_itself() {
    let mut t = Latex::new("master-only");
    let main = "\\documentclass{article}\n";
    file(&t, "o/main.tex", main);
    file(&t, "o/notes.tex", "x\n");
    assert_eq!(master(&mut t, "o/notes.tex"), at(&t, "o/main.tex"));
    file(&t, "o2/a.tex", main);
    file(&t, "o2/b.tex", main);
    file(&t, "o2/notes.tex", "x\n");
    assert_eq!(master(&mut t, "o2/notes.tex"), at(&t, "o2/notes.tex"));
}

// spec: packages/latex#R12
#[test]
fn a_master_outside_the_project_is_refused() {
    let mut t = Latex::new("master-outside");
    file(
        &t,
        "a.tex",
        "% Local Variables:\n% TeX-master: \"../../etc/evil\"\n% End:\n",
    );
    let found = master(&mut t, "a.tex");
    assert!(
        found.as_ref().unwrap_err().contains("outside the project"),
        "{found:?}"
    );
    // Building it is refused the same way, and nothing runs.
    assert!(t
        .run("TeX-command-master")
        .is_some_and(|e| e.contains("outside the project")));
    assert!(t.processes.spawned().is_empty());
    file(&t, "b.tex", "% !TEX root = main.sh\n");
    let found = master(&mut t, "b.tex");
    assert!(
        found.as_ref().unwrap_err().contains("not a .tex file"),
        "{found:?}"
    );
}
