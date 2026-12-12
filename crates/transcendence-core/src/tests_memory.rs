//! TD-29: tes kebocoran memori — setelah dispose, tidak ada runtime, task,
//! atau interval yang tertinggal di registry thread (bukti struktural yang
//! deterministik, berbeda dari pengukuran alokator).

use crate::node::el;
use crate::prelude::*;
use crate::testing::TestApp;

fn app_ber_interval_dan_task() -> TestApp {
    TestApp::new(|| {
        let c = Signal::new(0u32);
        move || {
            let c2 = c.clone();
            el("button")
                .id("b")
                .on_click(move || {
                    let c3 = c2.clone();
                    crate::task::spawn(async move {
                        c3.update(|x| *x += 1);
                    });
                })
                .child(c.get())
                .into()
        }
    })
}

#[test]
fn setelah_dispose_tidak_ada_runtime_dan_task_yang_tersisa() {
    for _ in 0..30 {
        let app = app_ber_interval_dan_task();
        app.click("#b").unwrap();
        app.settle();
        drop(app);
        // Runtime yang sudah dispose/drop tidak boleh tinggal di ROOTS.
        assert!(
            crate::runtime::live_contexts().is_empty(),
            "runtime bocor: ada konteks hidup setelah dispose"
        );
        // Tidak ada task yang masih menunggu poll (task milik runtime
        // dibatalkan oleh dispose).
        let sisa = crate::task::snapshot();
        assert!(sisa.is_empty(), "task bocor setelah dispose: {sisa:?}");
    }
}

#[test]
fn executor_setelah_dispose_tidak_menunggu_apapun() {
    let app = app_ber_interval_dan_task();
    app.click("#b").unwrap();
    app.settle();
    drop(app);
    // run_ready mengembalikan false ketika tidak ada task siap — executor
    // kosong, tidak ada pekerjaan yang menggantung (bukan "zombie").
    assert!(
        !crate::task::run_ready(),
        "executor tidak boleh punya task siap setelah dispose"
    );
    assert!(crate::task::snapshot().is_empty());
}
