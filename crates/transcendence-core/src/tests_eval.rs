//! KB-05/R7: lifecycle `js::eval` — registry per runtime (bukan per thread),
//! batas waktu, dan bersih saat dispose/reload (R14).

use std::cell::RefCell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use crate::node::el;
use crate::prelude::*;
use crate::testing::TestApp;

#[test]
fn registry_per_runtime_insert_take_dan_clear() {
    let mut reg = crate::js::EvalPending::default();
    let (tx, _rx) = crate::task::oneshot::<Result<String, String>>();
    let id = reg.insert(tx, Some(Instant::now() + Duration::from_secs(30)));
    assert_eq!(reg.len(), 1);
    assert!(reg.take(id).is_some());
    assert!(reg.is_empty(), "entri sudah diambil");
    // drop Sender → pemanggil mendapat Err("permintaan JavaScript dibatalkan")
    // — jalur yang sama saat Runtime::dispose membersihkan registry.
}

#[test]
fn sweep_menggagalkan_yang_lewat_batas_waktu_dan_menyisakan_yang_belum() {
    let mut reg = crate::js::EvalPending::default();
    let (tx_lama, rx_lama) = crate::task::oneshot::<Result<String, String>>();
    let (tx_baru, _rx_baru) = crate::task::oneshot::<Result<String, String>>();
    let lama = reg.insert(tx_lama, Some(Instant::now() - Duration::from_secs(1)));
    let baru = reg.insert(tx_baru, Some(Instant::now() + Duration::from_secs(30)));
    assert_ne!(lama, baru, "id unik per registry");
    reg.sweep(Instant::now());
    assert_eq!(reg.len(), 1, "yang belum lewat batas tetap menunggu");
    // Balasan gagal sudah dikirim ke rx_lama (drop tanpa menerima = aman).
    drop(rx_lama);
}

#[test]
fn eval_dijawab_halaman_mengembalikan_hasil() {
    let app = TestApp::new(|| {
        let s = Signal::new(String::new());
        move || {
            let s2 = s.clone();
            el("button")
                .id("b")
                .on_click(move || {
                    let s3 = s2.clone();
                    crate::task::spawn(async move {
                        let r = crate::js::eval_timeout("return 7", Duration::from_secs(5)).await;
                        s3.set(format!("{r:?}"));
                    });
                })
                .child(s.get())
                .into()
        }
    });
    // on_eval terdaftar SEBELUM eval dikirim (klik), bukan sesudahnya.
    app.on_eval(|code| Ok(format!("jawab:{code}")));
    app.click("#b").unwrap();
    assert!(
        app.text("#b")
            .is_some_and(|t| t.contains(r#"Ok("jawab:return 7")"#)),
        "balasan dari halaman sampai ke pemanggil: {:?}",
        app.text("#b")
    );
}

#[test]
fn eval_tanpa_jawaban_gagal_timeout_pada_siklus_berikutnya() {
    let hasil = Rc::new(RefCell::new(None));
    let h = hasil.clone();
    let mut rt = crate::Runtime::with_setup(move || {
        let h = h.clone();
        crate::task::spawn(async move {
            let r = crate::js::eval_timeout("return 1", Duration::from_millis(40)).await;
            *h.borrow_mut() = Some(r);
        });
        || el("div").into()
    });
    rt.mount();
    crate::task::run_ready();
    let p = rt.update_if_dirty();
    assert!(
        matches!(p.last(), Some(crate::runtime::Patch::Eval { .. })),
        "eval dikirim"
    );
    // Tidak ada balasan: lewati deadline nyata, lalu siklus berikutnya
    // (run_ready → sweep_all) menggagalkan permintaan.
    std::thread::sleep(Duration::from_millis(80));
    crate::task::run_ready();
    let r = hasil
        .borrow()
        .clone()
        .expect("task selesai (tidak menggantung)");
    assert!(matches!(&r, Err(e) if e.contains("Timeout")), "{r:?}");
}

#[test]
fn eval_menunggu_bersih_saat_runtime_dispose() {
    let hasil = Rc::new(RefCell::new(None));
    let h = hasil.clone();
    let mut rt = crate::Runtime::with_setup(move || {
        let h = h.clone();
        crate::task::spawn(async move {
            let r = crate::js::eval_timeout("return 1", Duration::from_secs(30)).await;
            *h.borrow_mut() = Some(r);
        });
        || el("div").into()
    });
    rt.mount();
    crate::task::run_ready();
    rt.update_if_dirty();
    assert_eq!(rt.js_eval_len(), 1, "eval menunggu balasan");
    // dispose (dipanggil juga saat reload, R14) membatalkan task milik
    // runtime dan membersihkan registry.
    rt.dispose();
    assert_eq!(rt.js_eval_len(), 0, "registry bersih setelah dispose");
    crate::task::run_ready();
    assert_eq!(*hasil.borrow(), None, "task dibatalkan, tidak menggantung");
}
