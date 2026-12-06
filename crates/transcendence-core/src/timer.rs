//! Timer berulang yang bisa dibatalkan (ADR-004).

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

/// Pegangan untuk [`interval`]. Membuang handle **tidak** menghentikan timer;
/// panggil [`IntervalHandle::cancel`].
#[derive(Debug, Clone)]
pub struct IntervalHandle(Arc<AtomicBool>);

impl IntervalHandle {
    pub fn cancel(&self) {
        self.0.store(true, Ordering::SeqCst);
    }
    pub fn is_cancelled(&self) -> bool {
        self.0.load(Ordering::SeqCst)
    }
}

/// Timer yang diserahkan ke renderer platform untuk dijadwalkan.
#[derive(Clone)]
pub struct Timer {
    pub ms: u32,
    pub callback: Rc<dyn Fn()>,
    /// Renderer wajib berhenti memanggil `callback` (dan melepas sumber dayanya)
    /// begitu flag ini `true`.
    pub cancelled: Arc<AtomicBool>,
}

impl Timer {
    pub fn is_cancelled(&self) -> bool {
        self.cancelled.load(Ordering::SeqCst)
    }
}

type Scheduler = Box<dyn Fn(Timer)>;

thread_local! {
    static PENDING: RefCell<Vec<Timer>> = const { RefCell::new(Vec::new()) };
    static SCHEDULER: RefCell<Option<Scheduler>> = const { RefCell::new(None) };
    static ALL: RefCell<Vec<Arc<AtomicBool>>> = const { RefCell::new(Vec::new()) };
}

/// Jalankan `f` setiap `ms` milidetik sampai dibatalkan. Boleh dipanggil
/// kapan saja (setup, handler, atau task). `ms = 0` ditolak: timer tidak
/// dibuat, diagnostik dilaporkan, dan handle yang dikembalikan sudah batal.
///
/// Interval dimiliki owner aktif (komponen, effect, atau runtime) dan
/// dibatalkan otomatis saat owner itu dilepas; `f` dijalankan di owner itu.
pub fn interval(ms: u32, f: impl Fn() + 'static) -> IntervalHandle {
    let cancelled = Arc::new(AtomicBool::new(false));
    if ms == 0 {
        crate::diag::warn("interval(0, ..) ditolak: interval harus minimal 1 ms");
        cancelled.store(true, Ordering::SeqCst);
        return IntervalHandle(cancelled);
    }
    ALL.with(|a| {
        let mut a = a.borrow_mut();
        a.retain(|c| !c.load(Ordering::SeqCst));
        a.push(cancelled.clone());
    });
    let owner = crate::reactive::current_owner();
    let weak = owner.as_ref().map(Rc::downgrade);
    let flag = cancelled.clone();
    let callback = move || {
        if flag.load(Ordering::SeqCst) {
            return;
        }
        let owner = match &weak {
            Some(w) => match w.upgrade() {
                Some(o) if !o.is_disposed() => Some(o),
                _ => return, // owner sudah dilepas
            },
            None => None,
        };
        crate::reactive::with_owner(owner, || crate::reactive::batch(&f));
    };
    let timer = Timer {
        ms,
        callback: Rc::new(callback),
        cancelled: cancelled.clone(),
    };
    if let Some(o) = &owner {
        o.add_interval(IntervalHandle(cancelled.clone()));
    }
    let scheduled = SCHEDULER.with(|s| match &*s.borrow() {
        Some(sched) => {
            sched(timer.clone());
            true
        }
        None => false,
    });
    if !scheduled {
        PENDING.with(|p| p.borrow_mut().push(timer));
    }
    IntervalHandle(cancelled)
}

/// Dipakai renderer: pasang penjadwal. Timer yang dibuat sebelumnya langsung
/// dijadwalkan.
pub fn set_scheduler(f: impl Fn(Timer) + 'static) {
    let pending = PENDING.with(|p| std::mem::take(&mut *p.borrow_mut()));
    for t in pending {
        if !t.is_cancelled() {
            f(t);
        }
    }
    SCHEDULER.with(|s| *s.borrow_mut() = Some(Box::new(f)));
}

/// Lepas penjadwal (mis. saat aplikasi di-dispose).
pub fn clear_scheduler() {
    SCHEDULER.with(|s| *s.borrow_mut() = None);
}

/// Ambil timer yang belum dijadwalkan (untuk renderer tanpa penjadwal).
pub fn take_pending() -> Vec<Timer> {
    PENDING.with(|p| std::mem::take(&mut *p.borrow_mut()))
}

/// Batalkan semua timer di thread ini.
pub fn cancel_all() {
    ALL.with(|a| {
        for c in a.borrow_mut().drain(..) {
            c.store(true, Ordering::SeqCst);
        }
    });
    PENDING.with(|p| p.borrow_mut().clear());
}
