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
