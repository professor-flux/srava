//! Every thread Launcher starts is named `srava-<role>` and started with
//! `thread::Builder`, so a failure to start it is handled
//! (`docs/conventions.md`, Threads and processes). Structural: no source
//! under `launcher` calls the unnamed `thread::spawn`.

use std::path::{Path, PathBuf};

fn sources(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).expect("a directory") {
        let path = entry.expect("an entry").path();
        if path.is_dir() {
            // The pages and anything built are not Launcher's Rust.
            if !path.ends_with("app") && !path.ends_with("target") {
                sources(&path, out);
            }
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

#[test]
fn every_thread_launcher_starts_is_named() {
    // Spelt in pieces, so this file's own text is not what it finds.
    let unnamed = ["thread::", "spawn("].concat();
    let launcher = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let mut files = Vec::new();
    sources(&launcher, &mut files);
    assert!(!files.is_empty(), "no Launcher source was found");
    for file in files {
        let text = std::fs::read_to_string(&file).expect("a source file");
        assert!(
            !text.contains(&unnamed),
            "{} starts an unnamed thread",
            file.display()
        );
    }
}
