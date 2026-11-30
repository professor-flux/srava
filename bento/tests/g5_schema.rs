//! G5: the checked-in protocol schema equals the one generated from the types
//! (design §10). Regenerate with `BENTO_BLESS=1 cargo test --test g5_schema`.

#[test]
fn checked_in_schema_matches_the_types() {
    let generated =
        serde_json::to_string_pretty(&bento::contract::protocol::schema()).unwrap() + "\n";
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/schema/protocol.json");
    if std::env::var_os("BENTO_BLESS").is_some() {
        std::fs::write(path, &generated).unwrap();
        return;
    }
    let checked_in = std::fs::read_to_string(path).unwrap_or_default();
    assert!(
        checked_in == generated,
        "schema/protocol.json is stale; regenerate with BENTO_BLESS=1 cargo test --test g5_schema"
    );
}
