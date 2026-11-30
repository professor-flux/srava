//! G9: the pure folders do no I/O (design §3). A text match over every
//! `.rs` file under `src/contract/` and `src/agents/`, comment lines
//! skipped, for the forms an accidental read, write, process, network or
//! terminal call takes: the paths and macros in `FORBIDDEN`, the filesystem
//! methods `Path` adds, and a `use std…;` statement (read whole, so a
//! grouped import is caught) naming an I/O module. It is a list of forms,
//! not a proof: a deliberate alias such as `use std as s;` passes it.

use std::fs;
use std::path::{Path, PathBuf};

const PURE: [&str; 2] = ["src/contract", "src/agents"];
/// Text that names I/O wherever it appears on a code line.
const FORBIDDEN: [&str; 22] = [
    "fs::",
    "process::",
    "net::",
    "env::var",
    "std::env::",
    "io::stdin",
    "io::stdout",
    "io::stderr",
    "print!",
    "println!",
    "dbg!",
    "ureq",
    "File::",
    "Command::",
    ".exists(",
    ".try_exists(",
    ".is_file(",
    ".is_dir(",
    ".is_symlink(",
    ".read_dir(",
    ".metadata(",
    ".canonicalize(",
];
/// Names a `use std…;` statement may not import.
const FORBIDDEN_MODULES: [&str; 7] = ["fs", "process", "net", "env", "stdin", "stdout", "stderr"];

fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(dir).expect("pure folder exists") {
        let path = entry.expect("readable entry").path();
        if path.is_dir() {
            rust_files(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

/// Every hit in one file's text, as `(line, what)`.
fn hits(text: &str) -> Vec<(usize, String)> {
    let mut found = Vec::new();
    // The `use std…` statement being read, and the line it started on.
    let mut statement: Option<(usize, String)> = None;
    for (n, line) in text.lines().enumerate() {
        let code = line.trim_start();
        if code.starts_with("//") {
            continue;
        }
        for bad in FORBIDDEN {
            if code.contains(bad) {
                found.push((n + 1, bad.to_owned()));
            }
        }
        if statement.is_none() && code.starts_with("use std") {
            statement = Some((n + 1, String::new()));
        }
        if let Some((start, text)) = &mut statement {
            text.push_str(code);
            text.push(' ');
            if code.contains(';') {
                let words: Vec<&str> = text
                    .split(|c: char| !(c.is_alphanumeric() || c == '_'))
                    .collect();
                for module in FORBIDDEN_MODULES {
                    if words.contains(&module) {
                        found.push((*start, format!("use std … {module}")));
                    }
                }
                statement = None;
            }
        }
    }
    found
}

#[test]
fn pure_folders_do_no_io() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut files = Vec::new();
    for dir in PURE {
        rust_files(&root.join(dir), &mut files);
    }
    // A renamed or emptied folder must not make the guard pass by
    // scanning nothing.
    assert!(files.len() >= 9, "scanned only {} files", files.len());
    let mut all = Vec::new();
    for path in &files {
        let text = fs::read_to_string(path).expect("readable source");
        for (line, what) in hits(&text) {
            all.push(format!("{}:{line}: {what}", path.display()));
        }
    }
    assert!(all.is_empty(), "I/O in a pure folder:\n{}", all.join("\n"));
}

#[test]
fn the_forms_an_accident_takes_are_caught() {
    for text in [
        "use std::fs;",
        "use std::{collections::BTreeSet, fs};",
        "use std::{\n    collections::BTreeSet,\n    process::Command,\n};",
        "use std::env;\nfn f() { let _ = env::var(\"X\"); }",
        "fn f() { let _ = std::io::stdin(); }",
        "fn f() { let _ = std::fs::read(\"x\"); }",
        "fn f(p: &AbsPath) -> bool { p.as_path().exists() }",
        "fn f(p: &Path) -> bool { p.is_file() || p.is_dir() }",
        "fn f(p: &Path) { let _ = p.read_dir(); let _ = p.metadata(); }",
        "fn f(p: &Path) { let _ = p.canonicalize(); }",
        "fn f() { let _ = std::env::current_dir(); }",
        "fn f() { std::env::set_var(\"X\", \"1\"); }",
        "fn f() { println!(\"x\"); }",
        "fn f() { eprintln!(\"x\"); }",
        "fn f() { dbg!(1); }",
        "fn f() { let _ = std::io::stderr(); }",
        "use std::io::{stdin, Read};",
    ] {
        assert!(!hits(text).is_empty(), "missed: {text}");
    }
}

#[test]
fn pure_code_and_comments_are_not_hits() {
    for text in [
        "use std::collections::{BTreeMap, BTreeSet};",
        "use std::ffi::{OsStr, OsString};",
        "use crate::agents::env::EnvMap;",
        "fn claude_takes_the_prompt_on_stdin() {}",
        "// std::fs is named in a comment",
        "/// so is `Command::new` in a doc comment",
    ] {
        assert!(hits(text).is_empty(), "false hit: {text}");
    }
}
