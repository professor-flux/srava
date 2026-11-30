//! `shared.css` is the Rust constants a page reads, generated. A change
//! to any of them fails here until the file is regenerated with
//! `UPDATE_TOKENS=1 cargo test -p srava-surface --test tokens`.

use std::path::Path;

#[test]
fn shared_css_is_what_the_constants_generate() {
    let committed = Path::new(env!("CARGO_MANIFEST_DIR")).join("app/src/design/shared.css");
    let fresh = srava_surface::export_tokens();
    if std::env::var_os("UPDATE_TOKENS").is_some() {
        std::fs::write(&committed, &fresh).expect("shared.css written");
        return;
    }
    let have = std::fs::read_to_string(&committed).unwrap_or_default();
    assert!(
        fresh == have,
        "app/src/design/shared.css is stale: run UPDATE_TOKENS=1 cargo test -p srava-surface --test tokens"
    );
}
