#[test]
#[cfg_attr(miri, ignore)]
fn fail() {
    let t = trybuild::TestCases::new();
    t.compile_fail("tests/fail/*.rs");
    #[cfg(feature = "schema")]
    t.compile_fail("tests/fail/schema/*.rs");
    #[cfg(feature = "mem_dbg")]
    t.compile_fail("tests/fail/mem_dbg/*.rs");
}
