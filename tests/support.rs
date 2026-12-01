//! What the tests share: an edom with its real Racket runtime and the Lisp package
//! `edom-latex` declared with `use-package #:load-path`, trusted with the owner's typed
//! yes and loaded in a sandboxed runtime of its own, as the owner's init loads it (edom
//! decision 0191); a project on the real file system (the runtime reads the files itself);
//! and a fake latexmk that writes what a build writes: the log, the PDF and its SyncTeX
//! file.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub use edom_core::{FakeRun, MemProcesses, ProcessCommand, Value};
use edom_integration::{press, repo_root, type_text};
pub use edom_lisp_host::{HostConfig, InvokeOutcome, Session, SessionOutcome};
pub use edom_test_support::TempDir;

/// The package, its principal and the owner of its location list.
pub const PACKAGE: &str = "edom-latex";
/// Where the build's output goes.
pub const OUTPUT_BUFFER: &str = "*TeX output*";
/// The list of the last build's issues.
pub const ERRORS_BUFFER: &str = "*TeX errors*";

/// The package's source: this repository's main file.
pub fn package_source() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("edom-latex.rkt")
}

pub const MAIN: &str =
    "\\documentclass{article}\n\\begin{document}\nHello.\n\n\\input{chapter}\n\n\
                        \\foo\n\\end{document}\n";
pub const CHAPTER: &str = "A chapter.\n\nWith $a_b mistakes.\n\n\\cite{knuth84}\n";
/// A log with two errors, three warnings and two bad boxes, in main.tex and chapter.tex.
pub const LOG: &str = include_str!("fixtures/main.log");
pub const CLEAN_LOG: &str = "This is pdfTeX\n(./main.tex\n[1]\n)\nOutput written on main.pdf.\n";
const PDF: &[u8] = b"%PDF-1.5\n1 0 obj\n<<>>\nendobj\ntrailer\n<<>>\n%%EOF\n";
const SYNCTEX: &str = "SyncTeX Version:1\nInput:1:./main.tex\nUnit:1\nX Offset:0\nY Offset:0\n\
                       Content:\n{1\n(1,3:4736286,7090176:26673152,655360,0\nx1,3:4736286,7090176\n\
                       )\n}1\n";

fn gzip(text: &[u8]) -> Vec<u8> {
    let mut out = vec![0x1f, 0x8b, 8, 0, 0, 0, 0, 0, 0, 3];
    out.extend(miniz_oxide::deflate::compress_to_vec(text, 6));
    out.extend([0, 0, 0, 0]);
    out.extend(u32::try_from(text.len()).unwrap().to_le_bytes());
    out
}

/// A fake latexmk (or tectonic) that writes what a build writes in the directory it runs
/// in: `main.log` (what `log` holds then), `main.pdf` and `main.synctex.gz`.
pub fn fake_build(log: Arc<Mutex<String>>) -> impl Fn(&ProcessCommand) -> FakeRun + Send + Sync {
    move |command| {
        let dir = command.dir.clone().expect("run in the master's directory");
        std::fs::write(dir.join("main.log"), log.lock().unwrap().as_bytes()).unwrap();
        std::fs::write(dir.join("main.pdf"), PDF).unwrap();
        std::fs::write(dir.join("main.synctex.gz"), gzip(SYNCTEX.as_bytes())).unwrap();
        FakeRun::prints("Latexmk: Run number 1 of rule 'pdflatex'\nOutput written on main.pdf\n")
    }
}

/// How a test's edom is made.
pub struct Options {
    /// The project's directory is trusted.
    pub trusted: bool,
    /// The package may read and write the project's files (its `files` power, answered).
    pub files: bool,
    /// The programs run: fakes, or the real ones.
    pub real_programs: bool,
    /// More lines for the init file, after the `use-package`.
    pub init: String,
    /// The whole init file in place of the `use-package` and `init`: its `#:source "..."`
    /// is made the package under test's `#:load-path`.
    pub whole_init: Option<String>,
    /// Files visited before the Lisp starts, so before the package loads.
    pub visited_first: Vec<PathBuf>,
}

impl Default for Options {
    fn default() -> Options {
        Options {
            trusted: true,
            files: true,
            real_programs: false,
            init: String::new(),
            whole_init: None,
            visited_first: Vec::new(),
        }
    }
}

/// An edom with the package, a document in `p/` (a project: it has `.git`), and a fake
/// latexmk whose log is `log`.
pub struct Latex {
    pub s: Session,
    /// The temporary directory everything is in, removed when the test ends.
    pub dir: TempDir,
    /// The project: `main.tex`, `chapter.tex`, `notes.txt`.
    pub p: PathBuf,
    pub processes: Arc<MemProcesses>,
    /// What the fake latexmk writes as its log.
    pub log: Arc<Mutex<String>>,
}

impl Latex {
    pub fn new(tag: &str) -> Latex {
        Latex::with(tag, Options::default())
    }

    pub fn with(tag: &str, options: Options) -> Latex {
        let dir = TempDir::new(&format!("latex-{tag}"));
        let p = dir.path().join("p");
        std::fs::create_dir_all(p.join(".git")).unwrap();
        std::fs::write(p.join("main.tex"), MAIN).unwrap();
        std::fs::write(p.join("chapter.tex"), CHAPTER).unwrap();
        std::fs::write(p.join("notes.txt"), "notes\n").unwrap();
        Latex::in_dir(dir, p, options)
    }

    /// The edom for project `p` in `dir`, whose files the test made.
    pub fn in_dir(dir: TempDir, p: PathBuf, options: Options) -> Latex {
        let pkg = dir.path().join("pkg");
        std::fs::create_dir_all(&pkg).unwrap();
        std::fs::copy(package_source(), pkg.join("edom-latex.rkt")).unwrap();
        let store = dir.path().join("store");
        let init = dir.path().join("init.rkt");
        let text = match &options.whole_init {
            Some(text) => {
                let start = text.find("#:source \"").expect("a #:source");
                let end = start + 10 + text[start + 10..].find('"').unwrap() + 1;
                format!(
                    "{}#:load-path {:?}{}",
                    &text[..start],
                    pkg.display(),
                    &text[end..]
                )
            }
            None => format!(
                "#lang control\n(use-package edom-latex #:load-path {:?})\n{}\n",
                pkg.display(),
                options.init
            ),
        };
        std::fs::write(&init, text).unwrap();
        let root = repo_root();
        let mut config = HostConfig::new(&root);
        config.invoke_budget = Duration::from_secs(30);
        config.init_files = vec![root.join(edom_lisp_host::DEFAULT_INIT), init];
        // A package of the store runs only in the sandbox (spec/security/principals.md#R70).
        config.sandbox = Some(edom_integration::test_sandbox(
            "latex",
            &[store.clone(), pkg.clone()],
        ));
        let log = Arc::new(Mutex::new(LOG.to_owned()));
        let processes = Arc::new(MemProcesses::new());
        processes.program("latexmk", fake_build(log.clone()));
        let mut editor = edom_dist::editor();
        if !options.real_programs {
            editor.set_process_runner(processes.clone());
        }
        editor.set_web_host(true);
        editor.set_evil(true);
        editor.set_package_store(Some(store)).unwrap();
        if options.trusted {
            editor.trust_directory(&p, false).unwrap();
        }
        if options.files {
            editor.grant(
                edom_core::Grant::new(PACKAGE, edom_core::GrantKind::File, p.to_string_lossy()),
                true,
            );
        }
        for file in &options.visited_first {
            editor.open_file(file).unwrap();
        }
        let s = Session::start_lisp(&config)
            .and_then(|starting| starting.finish(editor))
            .expect("the Lisp runtime starts (run inside `nix develop`, after `just build-lisp`)");
        let mut latex = Latex {
            s,
            dir,
            p,
            processes,
            log,
        };
        // Fetched (read) once the init has loaded; trusted with the owner's typed yes.
        latex.until("the trust question", |s| {
            prompt(s).starts_with("Trust package edom-latex")
        });
        type_text(&mut latex.s, "yes");
        press(&mut latex.s, "RET");
        latex.until("the package loaded", |s| {
            s.editor.package_enabled(PACKAGE)
                && s.editor.command("TeX-command-master").is_some()
                && !s.editor.is_lazy_stub("TeX-command-master")
                && s.editor.function_info("TeX-master-directory").is_some()
        });
        latex
    }

    /// Pump until `done`, or fail saying what never came, with the echo area and the log.
    pub fn until(&mut self, what: &str, done: impl Fn(&Session) -> bool) {
        let start = Instant::now();
        while !done(&self.s) {
            self.s.send_events();
            self.s.pump();
            assert!(
                start.elapsed() < Duration::from_secs(60),
                "never: {what}\necho area: {:?}\nprompt: {:?}\n{}",
                self.s.editor.message(),
                prompt(&self.s),
                self.s.editor.message_log()
            );
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    /// Pump a little: what is queued is done.
    pub fn settle(&mut self) {
        for _ in 0..20 {
            self.s.send_events();
            self.s.pump();
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    /// Visit `path` and wait for the package's keys there (or not, outside a LaTeX buffer).
    pub fn open(&mut self, path: impl AsRef<Path>) -> u64 {
        let b = self.s.editor.open_file(path.as_ref()).unwrap();
        let latex = path.as_ref().extension().is_some_and(|e| e == "tex");
        self.until("the package's keys follow the mode", |s| {
            keys_on(s, b) == latex
        });
        b
    }

    /// Press `keys`, and wait for the Lisp they ran.
    pub fn keys(&mut self, keys: &str) -> SessionOutcome {
        let outcome = press(&mut self.s, keys);
        self.settle();
        outcome
    }

    /// Run `command` as `M-x` would; the error it failed with, if it did.
    pub fn run(&mut self, command: &str) -> Option<String> {
        let outcome = self.s.run_command(command, None);
        self.settle();
        failure(outcome)
    }

    /// The echo area now.
    pub fn message(&self) -> String {
        self.s.editor.message().unwrap_or_default().to_owned()
    }

    /// Wait for the echo area to start with `prefix`.
    pub fn until_message(&mut self, prefix: &str) {
        let wanted = prefix.to_owned();
        self.until(&format!("the echo area says {prefix:?}"), move |s| {
            s.editor.message().is_some_and(|m| m.starts_with(&wanted))
        });
    }

    /// Call function `name` of the registry with `args` through the core, as another
    /// package would, and wait for its answer.
    pub fn call(&mut self, name: &str, args: Vec<Value>) -> Result<Value, String> {
        use edom_api::host::Host;
        let answer = Arc::new(Mutex::new(None));
        let keep = answer.clone();
        self.s.editor.api().call(name, args, move |_, value| {
            *keep.lock().unwrap() = Some(value.map_err(|e| e.message));
        });
        let wait = answer.clone();
        self.until(&format!("{name} answers"), move |_| {
            wait.lock().unwrap().is_some()
        });
        let value = answer.lock().unwrap().take();
        value.unwrap()
    }

    /// The text of the buffer named `name`.
    pub fn text_of(&self, name: &str) -> String {
        let b = self
            .s
            .editor
            .find_buffer(name)
            .unwrap_or_else(|| panic!("no buffer {name}"));
        self.s.editor.buffer(b).unwrap().text()
    }

    /// The package's location list: `(file, line, message)` each.
    pub fn locations(&self) -> Vec<(Option<PathBuf>, Option<usize>, String)> {
        self.s
            .editor
            .locations(PACKAGE)
            .iter()
            .map(|l| match &l.place {
                Some(edom_core::locations::Place::File { path, line }) => {
                    (Some(path.clone()), *line, l.message.clone())
                }
                _ => (None, None, l.message.clone()),
            })
            .collect()
    }

    /// Build with `C-c C-c` in the current buffer and wait for its summary.
    pub fn build(&mut self, summary: &str) {
        self.s.editor.set_message("");
        self.keys("C-c C-c");
        self.until_message(summary);
    }
}

/// The open prompt's text, if any.
pub fn prompt(s: &Session) -> String {
    s.editor
        .minibuffer()
        .map(|m| m.prompt().to_owned())
        .unwrap_or_default()
}

/// Whether the package's keys are on in buffer `b` (`edom-latex-mode`).
pub fn keys_on(s: &Session, b: u64) -> bool {
    s.editor.setting_in("edom-latex-mode", b) == Some(Value::Bool(true))
}

/// The error a command failed with, if it did.
pub fn failure(outcome: SessionOutcome) -> Option<String> {
    match outcome {
        SessionOutcome::Lisp {
            outcome: InvokeOutcome::Failed(error),
            ..
        } => Some(error.message),
        SessionOutcome::Core(edom_core::KeyOutcome::Failed { error, .. }) => Some(error.message),
        _ => None,
    }
}

/// The command `key` runs in the current buffer, as describe-key says.
pub fn described(s: &Session, key: &str) -> Option<String> {
    s.editor
        .describe_key(&key.parse().unwrap())
        .map(|d| d.command.clone())
}
