//! Fase 5C (D4/ADR-004): kebijakan panic fail-fast — Driver menandai runtime
//! gagal, panic merambat, dan TestApp tidak melanjutkan di atas runtime basi.

use std::panic::{catch_unwind, AssertUnwindSafe};

use crate::node::{el, Node};
use crate::testing::TestApp;

#[test]
fn panic_di_handler_ditandai_fail_fast_dan_merambat() {
    let app = TestApp::new(|| {
        move || {
            el("button")
                .id("b-panic")
                .on_click(|| panic!("panic-deliberate-probe"))
                .into()
        }
    });
    // Panic pertama merambat ke pemanggil (lokasi dapat ditelusuri).
    let r = catch_unwind(AssertUnwindSafe(|| {
        let _ = app.click("#b-panic");
    }));
    assert!(r.is_err(), "panic di handler harus merambat ke pemanggil");
    assert!(app.is_failed(), "runtime harus ditandai gagal (fail-fast)");
    let msg = app.panic_message().expect("pesan panic tersimpan");
    assert!(msg.contains("panic-deliberate-probe"), "{msg}");

    // Panggilan berikutnya tidak diam-diam ("UI basi tanpa error"): settle
    // panik dengan pesan panic tersimpan.
    let r2 = catch_unwind(AssertUnwindSafe(|| app.click("#b-panic")));
    let e = r2.expect_err("klik di atas runtime gagal tidak boleh diam-diam");
    let text = e
        .downcast_ref::<String>()
        .cloned()
        .or_else(|| e.downcast_ref::<&str>().map(|s| (*s).to_string()))
        .unwrap_or_default();
    assert!(
        text.contains("fail-fast") && text.contains("panic-deliberate-probe"),
        "{text}"
    );
}

#[test]
fn panic_di_render_pertama_merambat_dan_menandai_gagal() {
    let r = catch_unwind(AssertUnwindSafe(|| {
        TestApp::new(|| panic!("panic-deliberate-render") as fn() -> Node)
    }));
    assert!(r.is_err(), "panic di render awal harus merambat");
}
