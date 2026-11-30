//! G10: each folder imports only folders to its left (design §3):
//! `contract ← agents ← store ← install ← serve`. A text match for
//! `crate::<folder>` over every `.rs` file of each folder, comment lines
//! skipped, up to the file's `#[cfg(test)]` — a test may reach further.

use std::fs;
use std::path::{Path, PathBuf};

const ORDER: [&str; 5] = ["contract", "agents", "store", "install", "serve"];

fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(dir).expect("folder exists") {
        let path = entry.expect("readable entry").path();
        if path.is_dir() {
            rust_files(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

/// Every folder named by `crate::<folder>` that `folder` may not import, as
/// `(line, folder)`, in the code before the first `#[cfg(test)]`.
fn upward(folder: &str, text: &str) -> Vec<(usize, &'static str)> {
    let rank = ORDER
        .iter()
        .position(|f| *f == folder)
        .expect("known folder");
    let mut found = Vec::new();
    for (n, line) in text.lines().enumerate() {
        let code = line.trim_start();
        if code.starts_with("#[cfg(test)]") {
            break;
        }
        if code.starts_with("//") {
            continue;
        }
        for later in &ORDER[rank + 1..] {
            if code.contains(&format!("crate::{later}")) {
                found.push((n + 1, *later));
            }
        }
    }
    found
}

#[test]
fn each_folder_imports_only_folders_to_its_left() {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut all = Vec::new();
    for folder in ORDER {
        let mut files = Vec::new();
        rust_files(&src.join(folder), &mut files);
        assert!(!files.is_empty(), "{folder}/ has no files");
        for path in &files {
            let text = fs::read_to_string(path).expect("readable source");
            for (line, later) in upward(folder, &text) {
                all.push(format!("{}:{line}: imports {later}/", path.display()));
            }
        }
    }
    assert!(all.is_empty(), "folder order broken:\n{}", all.join("\n"));
}

#[test]
fn an_upward_import_is_caught_and_a_test_or_comment_is_not() {
    assert_eq!(
        upward("contract", "use crate::agents::registry;"),
        [(1, "agents")]
    );
    assert_eq!(
        upward("store", "use crate::serve::core::Bento;"),
        [(1, "serve")]
    );
    assert!(upward("serve", "use crate::contract::protocol::*;").is_empty());
    assert!(upward("contract", "// crate::agents::registry::root_vars").is_empty());
    assert!(upward(
        "contract",
        "fn f() {}\n#[cfg(test)]\nmod tests {\n    use crate::agents::registry;\n}"
    )
    .is_empty());
}
