//! What cannot be built wrong does not compile: a stroke with no points, a
//! point in one space used as another, a snapshot with no screens, or one
//! assembled by hand rather than taken.

#[test]
fn structure_what_cannot_be_built_wrong_does_not_compile() {
    trybuild::TestCases::new().compile_fail("tests/ui/*.rs");
}
