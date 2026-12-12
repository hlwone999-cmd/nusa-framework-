//! Regression test Fase 2: async/platform bridge (ADR-013, ADR-014).

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

use crate::task::{self, TaskStatus};
use crate::tests::capture_diag;

// ---------------------------------------------------------------------------
// Executor: fairness dan diagnostik
// ---------------------------------------------------------------------------

#[test]
fn self_waking_task_cannot_starve_the_ui_thread() {
    let wakes = Arc::new(AtomicUsize::new(0));
    let w = wakes.clone();
    task::set_notifier(move || {
        w.fetch_add(1, Ordering::SeqCst);
    });
    let spins = Rc::new(Cell::new(0u64));
    let s = spins.clone();
    let hog = task::spawn(async move {
        loop {
            s.set(s.get() + 1);
            task::yield_now().await; // selalu siap lagi
        }
    });
    let done = Rc::new(Cell::new(false));
    let d = done.clone();
    task::spawn(async move {
        task::yield_now().await;
        d.set(true);
    });
    wakes.store(0, Ordering::SeqCst);

    // Sebelum Fase 2 panggilan ini tidak pernah kembali.
    assert!(task::run_ready());
    assert!(done.get(), "task lain tetap mendapat giliran");
    assert!(spins.get() <= task::POLL_BUDGET as u64);
    assert!(
        wakes.load(Ordering::SeqCst) >= 1,
        "renderer dibangunkan lagi untuk sisa antrean"
    );
    let before = spins.get();
    task::run_ready();
    assert!(spins.get() > before, "task berlanjut di giliran berikutnya");
    hog.abort();
    task::run_ready();
}

#[test]
fn ready_tasks_run_round_robin() {
    let log: Rc<RefCell<Vec<&'static str>>> = Rc::default();
    for name in ["a", "b"] {
        let l = log.clone();
        task::spawn(async move {
            for _ in 0..3 {
                l.borrow_mut().push(name);
                task::yield_now().await;
            }
        });
    }
    task::run_ready();
    assert_eq!(*log.borrow(), vec!["a", "b", "a", "b", "a", "b"]);
}

#[test]
fn slow_poll_is_reported_once_per_task() {
    let diag = capture_diag();
    let h = task::spawn(async {
        std::thread::sleep(std::time::Duration::from_millis(60));
        task::yield_now().await;
        std::thread::sleep(std::time::Duration::from_millis(60));
    });
    task::run_ready();
    assert_eq!(h.status(), TaskStatus::Completed);
    let msgs: Vec<String> = diag
        .borrow()
        .iter()
        .filter(|m| m.contains("memblokir thread UI"))
        .cloned()
        .collect();
    assert_eq!(msgs.len(), 1, "{msgs:?}");
    assert!(msgs[0].contains(&format!("task #{}", h.id())));
}

#[test]
fn snapshot_lists_pending_tasks_with_poll_counts() {
    let h = task::spawn(async {
        task::yield_now().await;
        std::future::pending::<()>().await;
    });
    let info = |id| task::snapshot().into_iter().find(|t| t.id == id);
    assert_eq!(info(h.id()).unwrap().polls, 0);
    task::run_ready();
    let t = info(h.id()).unwrap();
    assert_eq!(t.polls, 2);
    assert!(!t.owned);
    assert!(t.age_ms.is_some_and(|a| a >= 0.0));
    h.abort();
    assert!(
        info(h.id()).is_none(),
        "task yang dibatalkan hilang dari snapshot"
    );
}

#[test]
fn clock_can_be_replaced_by_the_renderer() {
    fn fixed() -> f64 {
        1234.5
    }
    crate::clock::set_clock(fixed);
    assert_eq!(crate::clock::now_ms(), Some(1234.5));
}

// ---------------------------------------------------------------------------
// HTTP: validasi permintaan dan tipe error
// ---------------------------------------------------------------------------

#[test]
fn http_requests_are_validated_before_sending() {
    use crate::http::{ErrorKind, Request};
    use std::time::Duration;
    let ok = Request::new("GET", "https://contoh.id/a?b=c").header("X-Token", "abc");
    assert_eq!(ok.validate(), Ok(()));
    assert!(Request::new("PATCH", "HTTP://contoh.id").validate().is_ok());
    // URL relatif tetap boleh (di web di-resolve terhadap halaman).
    for url in ["/api/data", "data.json", "//cdn.contoh.id/x", "?q=1"] {
        assert!(Request::new("GET", url).validate().is_ok(), "{url}");
    }
    assert_eq!(Request::new("GET", "/api").scheme(), None);
    assert_eq!(Request::new("GET", "https://a.b").scheme(), Some("https"));

    let invalid = |r: Request| r.validate().unwrap_err().kind;
    for url in [
        "file:///etc/passwd",
        "javascript:alert(1)",
        "ftp://contoh.id",
        "data:text/plain,hai",
        "blob:https://a.b/1",
        "",
        "https://contoh.id/a b",
        "https://contoh.id/\n",
    ] {
        assert_eq!(
            invalid(Request::new("GET", url)),
            ErrorKind::InvalidRequest,
            "{url}"
        );
    }
    for m in ["", "GE T", "GET\r\n", "GÉT"] {
        assert_eq!(
            invalid(Request::new(m, "https://a.b")),
            ErrorKind::InvalidRequest,
            "{m:?}"
        );
    }
    // Header injection.
    let r = Request::new("GET", "https://a.b").header("X-A", "1\r\nSet-Cookie: x=1");
    assert_eq!(invalid(r), ErrorKind::InvalidRequest);
    let r = Request::new("GET", "https://a.b").header("X A", "1");
    assert_eq!(invalid(r), ErrorKind::InvalidRequest);
    let r = Request::new("GET", "https://a.b").timeout(Duration::ZERO);
    assert_eq!(invalid(r), ErrorKind::InvalidRequest);
}

#[test]
fn http_limits_have_documented_defaults_and_can_be_overridden() {
    use crate::http::*;
    use std::time::Duration;
    let r = Request::new("GET", "https://a.b");
    assert_eq!(r.effective_timeout(), DEFAULT_TIMEOUT);
    assert_eq!(r.effective_max_response_bytes(), DEFAULT_MAX_RESPONSE_BYTES);
    let r = r.timeout(Duration::from_millis(250)).max_response_bytes(64);
    assert_eq!(r.effective_timeout(), Duration::from_millis(250));
    assert_eq!(r.effective_max_response_bytes(), 64);
}

#[test]
fn http_errors_are_structured_and_convert_to_string() {
    use crate::http::{timed_out, too_large, Error, ErrorKind};
    let e = timed_out(std::time::Duration::from_millis(1500));
    assert!(e.is_timeout() && !e.is_canceled());
    assert_eq!(
        e.to_string(),
        "HTTP batas waktu habis: tidak selesai dalam 1500 ms"
    );
    assert_eq!(too_large(10).kind, ErrorKind::TooLarge);
    // Kode 0.x yang memakai Result<_, String> tetap bisa memakai `?`.
    fn lama() -> Result<(), String> {
        Err(Error::new(ErrorKind::Canceled, "x"))?;
        Ok(())
    }
    assert_eq!(lama().unwrap_err(), "HTTP dibatalkan: x");
}

// ---- IPC: decode event ketat (ADR-014) ----

#[test]
fn event_messages_are_strictly_validated() {
    use crate::wire::{parse_event, MAX_EVENT_BYTES};
    let ok = |m: &str| parse_event(m).map(|(id, e)| (id, e.name, e.checked, e.key, e.value));
    assert_eq!(
        ok("7\x1finput\x1f0\x1f\x1fhalo\x1fdunia").unwrap(),
        (7, "input".into(), false, "".into(), "halo\x1fdunia".into())
    );
    assert_eq!(ok("3\x1fkeydown\x1f1\x1fEnter\x1f").unwrap().3, "Enter");
    assert!(ok("4\x1fmy:custom-event.x\x1f0\x1f\x1f").is_ok());
    let rejected = [
        "",
        "x",
        "7\x1fclick\x1f0\x1f",                     // field kurang
        "-1\x1fclick\x1f0\x1f\x1f",                // id negatif
        "+7\x1fclick\x1f0\x1f\x1f",                // tanda plus
        "99999999999\x1fclick\x1f0\x1f\x1f",       // melebihi u32
        "7\x1f\x1f0\x1f\x1f",                      // nama kosong
        "7\x1fon click\x1f0\x1f\x1f",              // spasi di nama
        "7\x1fklik<script>\x1f0\x1f\x1f",          // karakter terlarang
        "7\x1fclick\x1ftrue\x1f\x1f",              // checked bukan 0/1
        "7\x1fclick\x1f0\x1fa\nb\x1f",             // kontrol di key
        "0\x1fhapus-semua\x1f0\x1f\x1f",           // event sistem tak dikenal
        "0\x1froute\x1f0\x1f\x1fhalaman",          // route tanpa '/'
        "0\x1froute\x1f0\x1f\x1f/a\nb",            // kontrol di route
        "0\x1feval\x1f0\x1f\x1fx\x1eok\x1e1",      // id eval bukan angka
        "0\x1feval\x1f0\x1f\x1f1\x1emungkin\x1e1", // status eval tak dikenal
    ];
    for m in rejected {
        assert!(parse_event(m).is_err(), "harus ditolak: {m:?}");
    }
    let long_name = format!("7\x1f{}\x1f0\x1f\x1f", "a".repeat(65));
    assert!(parse_event(&long_name).is_err());
    let long_route = format!("0\x1froute\x1f0\x1f\x1f/{}", "a".repeat(2048));
    assert!(parse_event(&long_route).is_err());
    let big = format!("7\x1finput\x1f0\x1f\x1f{}", "a".repeat(MAX_EVENT_BYTES));
    let e = parse_event(&big).unwrap_err();
    assert_eq!(e.eval_id, None);
    // Kompatibel: decode_event = parse_event().ok()
    assert!(crate::wire::decode_event("7\x1fclick\x1ftrue\x1f\x1f").is_none());
    // Event sistem yang sah.
    for m in [
        "0\x1fready\x1f0\x1f\x1f",
        "0\x1froute\x1f0\x1f\x1f/produk/1",
        "0\x1feval\x1f0\x1f\x1f12\x1eerr\x1epesan",
        "0\x1fopen\x1f0\x1f\x1fhttps://contoh.invalid/",
        "0\x1fjs-error\x1f0\x1f\x1fReferenceError @3",
    ] {
        assert!(parse_event(m).is_ok(), "harus diterima: {m:?}");
    }
}

#[test]
fn oversized_eval_result_fails_the_pending_eval_instead_of_hanging() {
    use crate::runtime::Patch;
    use crate::wire::{parse_event, MAX_EVENT_BYTES};
    let out: Rc<RefCell<Option<Result<String, String>>>> = Rc::new(RefCell::new(None));
    let o = out.clone();
    let mut rt = crate::Runtime::with_setup(move || {
        crate::task::spawn(async move {
            *o.borrow_mut() = Some(crate::js::eval("return 'x'.repeat(2e6)").await);
        });
        || crate::node::el("div").into()
    });
    let mut patches = rt.mount();
    task::run_ready();
    patches.extend(rt.update_if_dirty());
    let id = patches
        .iter()
        .find_map(|p| match p {
            Patch::Eval { id, .. } => Some(*id),
            _ => None,
        })
        .expect("perintah eval dikirim");
    let msg = format!(
        "0\x1feval\x1f0\x1f\x1f{id}\x1eok\x1e{}",
        "x".repeat(MAX_EVENT_BYTES)
    );
    let e = parse_event(&msg).unwrap_err();
    assert_eq!(e.eval_id, Some(id));
    let diags = capture_diag();
    crate::wire::report_event_error(&e);
    assert!(
        diags.borrow().iter().any(|d| d.contains("1 MiB")),
        "{:?}",
        diags.borrow()
    );
    // Driver::receive menyerahkan penolakan ke registry runtime (KB-05/R7);
    // di sini jalur yang sama dipanggil langsung lewat accessor Runtime.
    if let Some(tx) = rt.js_eval_take(e.eval_id.unwrap()) {
        tx.send(Err(e.reason.to_string()));
    }
    task::run_ready();
    let r = out
        .borrow_mut()
        .take()
        .expect("eval selesai, tidak menggantung");
    assert!(r.unwrap_err().contains("1 MiB"));
}

#[test]
fn runtime_ignores_unknown_system_events_and_route_still_normalizes() {
    let route = Rc::new(RefCell::new(String::new()));
    let r = route.clone();
    let mut rt = crate::Runtime::new(move || {
        *r.borrow_mut() = crate::router::current();
        crate::node::el("div").into()
    });
    rt.mount();
    let (id, ev) = crate::wire::parse_event("0\x1froute\x1f0\x1f\x1f/a/b").unwrap();
    rt.dispatch(id, ev);
    assert_eq!(*route.borrow(), "/a/b");
}
