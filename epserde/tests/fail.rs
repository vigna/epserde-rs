#[test]
#[cfg_attr(miri, ignore)]
fn fail() {
    let t = trybuild::TestCases::new();
    t.compile_fail("tests/fail/*.rs");
    // The crate of attribute macros is not in the published package
    if std::path::Path::new("tests/attr/Cargo.toml").exists() {
        t.compile_fail("tests/fail/attr/*.rs");
    }
    #[cfg(feature = "schema")]
    t.compile_fail("tests/fail/schema/*.rs");
    #[cfg(feature = "mem_dbg")]
    t.compile_fail("tests/fail/mem_dbg/*.rs");
}
