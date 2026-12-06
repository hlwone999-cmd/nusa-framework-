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
