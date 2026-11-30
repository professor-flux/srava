//! `bindings.ts` is the Rust contract, generated. A change to any
//! command or type fails here until the file is regenerated with
//! `UPDATE_BINDINGS=1 cargo test -p srava-surface --test bindings`.

use std::path::Path;

#[test]
fn bindings_ts_is_what_the_contract_generates() {
    let committed = Path::new(env!("CARGO_MANIFEST_DIR")).join("app/src/bindings.ts");
    if std::env::var_os("UPDATE_BINDINGS").is_some() {
        srava_surface::export_bindings(&committed).expect("bindings written");
        return;
    }
    let fresh = std::env::temp_dir().join(format!("srava-bindings-{}.ts", std::process::id()));
    srava_surface::export_bindings(&fresh).expect("bindings exported");
    let want = std::fs::read_to_string(&fresh).expect("exported bindings");
    let have = std::fs::read_to_string(&committed).unwrap_or_default();
    let _ = std::fs::remove_file(&fresh);
    assert!(
        want == have,
        "app/src/bindings.ts is stale: run UPDATE_BINDINGS=1 cargo test -p srava-surface --test bindings"
    );
}
