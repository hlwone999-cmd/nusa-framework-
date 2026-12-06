//! Compile-fail test `view!` (handoff §3.8): pesan error kompilator yang dilihat
//! pengguna untuk tag rusak, tag tidak ditutup, atribut tidak valid, dan event
//! yang salah. Perbarui `.stderr` dengan `TRYBUILD=overwrite cargo test -p transcendence
//! --test compile_fail` lalu periksa diff-nya.

#[test]
fn view_macro_errors() {
    trybuild::TestCases::new().compile_fail("tests/ui/*.rs");
}
