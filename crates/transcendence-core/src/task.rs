//! Executor async kecil yang berjalan di thread UI (ADR-004).
//!
//! Task boleh memegang `Signal` (tidak perlu `Send`). Renderer platform
//! memasang "notifier" yang membangunkan thread UI, lalu memanggil
//! [`run_ready`] dan merender ulang bila ada state yang berubah.

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::fmt;
use std::future::Future;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::pin::Pin;
use std::rc::{Rc, Weak};

use crate::reactive::{current_owner, with_owner, Owner};
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll, Wake, Waker};

type Task = Pin<Box<dyn Future<Output = ()>>>;
type Notify = Arc<dyn Fn() + Send + Sync>;

/// Status sebuah task.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TaskStatus {
    /// Belum selesai.
    Pending,
    /// Future selesai normal.
    Completed,
    /// Dibatalkan lewat [`TaskHandle::abort`] atau [`shutdown`].
    Aborted,
    /// Future panic saat dipoll; task dibuang.
    Panicked,
}

#[derive(Default)]
struct ReadyQueue {
    order: std::collections::VecDeque<u64>,
    queued: HashSet<u64>,
}

#[derive(Default)]
struct Shared {
    ready: Mutex<ReadyQueue>,
    notify: Mutex<Option<Notify>>,
}

impl Shared {
    fn wake(&self, id: u64) {
        {
            let mut q = self.ready.lock().unwrap_or_else(|e| e.into_inner());
            // Deduplikasi: task yang sudah antre tidak ditambahkan lagi.
            if !q.queued.insert(id) {
                return;
            }
            q.order.push_back(id);
        }
        self.notify();
    }

    fn take_ready(&self) -> Vec<u64> {
        let mut q = self.ready.lock().unwrap_or_else(|e| e.into_inner());
        q.queued.clear();
        std::mem::take(&mut q.order).into()
    }

    /// Ambil paling banyak `n` task siap dari depan antrean (FIFO).
    fn take_ready_upto(&self, n: usize) -> Vec<u64> {
        let mut q = self.ready.lock().unwrap_or_else(|e| e.into_inner());
        let n = n.min(q.order.len());
        let ids: Vec<u64> = q.order.drain(..n).collect();
        for id in &ids {
            q.queued.remove(id);
        }
        ids
    }

    fn has_ready(&self) -> bool {
        !self
            .ready
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .order
            .is_empty()
    }

    fn notify(&self) {
        let n = self
            .notify
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone();
        if let Some(n) = n {
            n();
        }
    }
}

struct TaskWaker {
    id: u64,
    shared: Arc<Shared>,
}

impl Wake for TaskWaker {
    fn wake(self: Arc<Self>) {
        self.shared.wake(self.id)
    }
}

/// Semua data satu task dalam satu entri (satu pencarian hash per poll).
struct TaskSlot {
    /// `None` selama future sedang dipoll.
    fut: Option<Task>,
    status: Rc<Cell<TaskStatus>>,
    /// Owner tempat task dibuat: konteks saat dipoll (runtime, route, owner
    /// untuk task/interval turunan).
    owner: Option<Weak<Owner>>,
    /// Data diagnostik.
    meta: Meta,
}

#[derive(Default)]
struct Executor {
    slots: HashMap<u64, TaskSlot>,
    next: u64,
}

#[derive(Clone, Copy)]
struct Meta {
    spawned_ms: Option<f64>,
    polls: u64,
    slow_reported: bool,
}

thread_local! {
    static EXEC: RefCell<Executor> = RefCell::new(Executor::default());
    static SHARED: Arc<Shared> = Arc::new(Shared::default());
}

/// Pegangan untuk task yang di-[`spawn`]. Membuang handle **tidak**
/// membatalkan task.
#[derive(Clone)]
pub struct TaskHandle {
    id: u64,
    status: Rc<Cell<TaskStatus>>,
}

impl fmt::Debug for TaskHandle {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("TaskHandle")
            .field("id", &self.id)
            .field("status", &self.status.get())
            .finish()
    }
}

impl TaskHandle {
    /// Batalkan task. Future dibuang dan tidak dipoll lagi. Tidak berpengaruh
    /// bila task sudah selesai.
    pub fn abort(&self) {
        if self.status.get() != TaskStatus::Pending {
            return;
        }
        self.status.set(TaskStatus::Aborted);
        // Ambil future dalam pinjaman singkat, buang di luar pinjaman:
        // Drop milik future boleh memanggil spawn/abort lagi.
        let slot = EXEC.with(|e| e.borrow_mut().slots.remove(&self.id));
        drop(slot);
    }

    pub fn status(&self) -> TaskStatus {
        self.status.get()
    }

    pub fn is_finished(&self) -> bool {
        self.status.get() != TaskStatus::Pending
    }

    /// Nomor task (sama dengan [`TaskInfo::id`] di [`snapshot`]).
    pub fn id(&self) -> u64 {
        self.id
    }
}

/// Jalankan future di thread UI. State yang diubah di dalamnya otomatis
/// memicu render ulang.
///
/// Task dimiliki owner aktif (komponen, effect, atau runtime): bila owner itu
/// dilepas, task dibatalkan otomatis (ADR-011). Task yang dibuat di luar owner
/// hanya berhenti lewat [`TaskHandle::abort`] atau [`shutdown`].
///
/// ```no_run
/// # use transcendence_core::prelude::*;
/// let data = Signal::new(String::new());
/// let d = data.clone();
/// let task = spawn(async move {
///     // let teks = transcendence::http::get("https://...").await;
///     d.set("selesai".into());
/// });
/// task.abort(); // bila tidak lagi dibutuhkan
/// ```
pub fn spawn(fut: impl Future<Output = ()> + 'static) -> TaskHandle {
    let status = Rc::new(Cell::new(TaskStatus::Pending));
    let owner = current_owner();
    let id = EXEC.with(|e| {
        let mut e = e.borrow_mut();
        e.next += 1;
        let id = e.next;
        e.slots.insert(
            id,
            TaskSlot {
                fut: Some(Box::pin(fut)),
                status: status.clone(),
                owner: owner.as_ref().map(Rc::downgrade),
                meta: Meta {
                    spawned_ms: crate::clock::now_ms(),
                    polls: 0,
                    slow_reported: false,
                },
            },
        );
        id
    });
    let handle = TaskHandle { id, status };
    if let Some(o) = owner {
        o.add_task(handle.clone()); // owner sudah dilepas → langsung dibatalkan
    }
    if handle.status() == TaskStatus::Pending {
        SHARED.with(|s| s.wake(id));
    }
    handle
}

/// Dipakai renderer: fungsi yang membangunkan thread UI (boleh dipanggil
/// dari thread lain).
pub fn set_notifier(f: impl Fn() + Send + Sync + 'static) {
    SHARED.with(|s| *s.notify.lock().unwrap_or_else(|e| e.into_inner()) = Some(Arc::new(f)));
}

pub(crate) fn panic_message(p: &(dyn std::any::Any + Send)) -> String {
    p.downcast_ref::<&str>()
        .map(|s| s.to_string())
        .or_else(|| p.downcast_ref::<String>().cloned())
        .unwrap_or_else(|| "panic tanpa pesan".into())
}

/// Batas jumlah poll dalam satu panggilan [`run_ready`]. Task yang masih siap
/// setelah batas ini dijalankan pada giliran berikutnya (renderer dibangunkan
/// lagi lewat notifier), sehingga thread UI sempat memproses input dan
/// merender.
pub const POLL_BUDGET: usize = 256;

/// Poll yang berjalan lebih lama dari ini (ms) dilaporkan sekali per task
/// lewat [`crate::diag`]: kode sinkron yang berat memblokir thread UI.
pub const SLOW_POLL_MS: f64 = 50.0;

/// Dipakai renderer: poll task yang siap, paling banyak [`POLL_BUDGET`] kali,
/// urut FIFO (task yang membangunkan dirinya sendiri masuk ke belakang
/// antrean). Mengembalikan `true` bila ada task yang dijalankan.
pub fn run_ready() -> bool {
    crate::js::sweep_all(); // KB-05/R7: gagalkan eval yang lewat batas waktu
    let shared = SHARED.with(|s| s.clone());
    let mut ran = false;
    let mut budget = POLL_BUDGET;
    // Waktu selesai satu poll dipakai sebagai waktu mulai poll berikutnya:
    // satu pembacaan jam per poll.
    let mut clock = crate::clock::now_ms();
    loop {
        if budget == 0 {
            if shared.has_ready() {
                shared.notify(); // lanjutkan di giliran event loop berikutnya
            }
            return ran;
        }
        let ids = shared.take_ready_upto(budget);
        if ids.is_empty() {
            return ran;
        }
        budget -= ids.len();
        for id in ids {
            let taken = EXEC.with(|e| {
                let mut e = e.borrow_mut();
                let slot = e.slots.get_mut(&id)?;
                let fut = slot.fut.take()?;
                Some((fut, slot.status.clone(), slot.owner.clone()))
            });
            let Some((mut task, status, owner)) = taken else {
                continue; // sudah selesai/dibatalkan
            };
            let owner = owner.and_then(|w| w.upgrade());
            ran = true;
            let waker = Waker::from(Arc::new(TaskWaker {
                id,
                shared: shared.clone(),
            }));
            let started = clock;
            let result = catch_unwind(AssertUnwindSafe(|| {
                with_owner(owner, || {
                    crate::reactive::batch(|| task.as_mut().poll(&mut Context::from_waker(&waker)))
                })
            }));
            clock = crate::clock::now_ms();
            let took = match (started, clock) {
                (Some(a), Some(b)) => Some(b - a),
                _ => None,
            };
            let finish = |s: TaskStatus| {
                if status.get() == TaskStatus::Pending {
                    status.set(s);
                }
                let slow = EXEC.with(|e| {
                    let mut slot = e.borrow_mut().slots.remove(&id)?;
                    note_poll(&mut slot.meta, took)
                });
                report_slow(id, slow);
            };
            match result {
                Ok(Poll::Pending) => {
                    let aborted = status.get() == TaskStatus::Aborted;
                    if aborted {
                        drop(task); // abort() dipanggil dari dalam task ini
                    } else {
                        // Satu borrow: kembalikan task dan catat poll-nya.
                        let (slow, orphan) = EXEC.with(|e| {
                            let mut e = e.borrow_mut();
                            match e.slots.get_mut(&id) {
                                Some(slot) => {
                                    slot.fut = Some(task);
                                    (note_poll(&mut slot.meta, took), None)
                                }
                                // Slot dihapus selama poll (shutdown).
                                None => (None, Some(task)),
                            }
                        });
                        drop(orphan);
                        report_slow(id, slow);
                    }
                }
                Ok(Poll::Ready(())) => {
                    finish(TaskStatus::Completed);
                    drop(task);
                }
                Err(p) => {
                    finish(TaskStatus::Panicked);
                    crate::diag::error(format!("task #{id} panic: {}", panic_message(&*p)));
                    drop(task);
                }
            }
        }
    }
}

/// Catat satu poll; mengembalikan durasinya bila perlu dilaporkan (sekali
/// per task).
fn note_poll(m: &mut Meta, took: Option<f64>) -> Option<f64> {
    m.polls += 1;
    match took {
        Some(ms) if ms > SLOW_POLL_MS && !m.slow_reported => {
            m.slow_reported = true;
            Some(ms)
        }
        _ => None,
    }
}

fn report_slow(id: u64, took: Option<f64>) {
    if let Some(ms) = took {
        crate::diag::warn(format!(
            "task #{id} memblokir thread UI {ms:.0} ms dalam satu poll; pindahkan kerja berat \
             ke thread lain atau sisipkan task::yield_now().await"
        ));
    }
}

/// Informasi diagnostik satu task yang belum selesai.
#[derive(Debug, Clone, PartialEq)]
pub struct TaskInfo {
    pub id: u64,
    /// Berapa kali future sudah dipoll.
    pub polls: u64,
    /// Umur task (ms), bila jam tersedia (lihat [`crate::clock`]).
    pub age_ms: Option<f64>,
    /// `true` bila task dimiliki owner (komponen/runtime/effect).
    pub owned: bool,
}

/// Daftar task yang belum selesai di thread ini, urut menurut id. Berguna
/// untuk menemukan task yang menggantung (umur besar, `polls` tidak naik).
pub fn snapshot() -> Vec<TaskInfo> {
    let now = crate::clock::now_ms();
    let mut out: Vec<TaskInfo> = EXEC.with(|e| {
        let e = e.borrow();
        e.slots
            .iter()
            .map(|(id, slot)| TaskInfo {
                id: *id,
                polls: slot.meta.polls,
                age_ms: match (now, slot.meta.spawned_ms) {
                    (Some(n), Some(s)) => Some(n - s),
                    _ => None,
                },
                owned: slot.owner.is_some(),
            })
            .collect()
    });
    out.sort_by_key(|t| t.id);
    out
}

/// Serahkan giliran: task berhenti sekali dan masuk ke belakang antrean, sehingga
/// task lain dan thread UI sempat berjalan. Gunakan di dalam loop yang panjang.
pub fn yield_now() -> impl Future<Output = ()> {
    struct YieldNow(bool);
    impl Future for YieldNow {
        type Output = ();
        fn poll(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<()> {
            if self.0 {
                return Poll::Ready(());
            }
            self.0 = true;
            cx.waker().wake_by_ref();
            Poll::Pending
        }
    }
    YieldNow(false)
}

/// Jumlah task yang belum selesai.
pub fn pending_count() -> usize {
    EXEC.with(|e| e.borrow().slots.len())
}

/// Batalkan semua task dan timer di thread ini. Dipanggil renderer saat
/// aplikasi ditutup/di-dispose.
pub fn shutdown() {
    let slots = EXEC.with(|e| std::mem::take(&mut e.borrow_mut().slots));
    for slot in slots.values() {
        if slot.status.get() == TaskStatus::Pending {
            slot.status.set(TaskStatus::Aborted);
        }
    }
    SHARED.with(|s| s.take_ready());
    drop(slots);
    crate::timer::cancel_all();
}

/// Kanal satu kali: dipakai untuk menyerahkan hasil dari thread lain
/// (mis. permintaan HTTP) ke task async.
pub fn oneshot<T>() -> (Sender<T>, Receiver<T>) {
    let s = Arc::new(Mutex::new(Slot {
        value: None,
        waker: None,
        closed: false,
    }));
    (Sender(Some(s.clone())), Receiver(s))
}

struct Slot<T> {
    value: Option<T>,
    waker: Option<Waker>,
    closed: bool,
}

/// Sisi pengirim [`oneshot`]. Bila di-drop tanpa mengirim, penerima
/// mendapat `Err(Canceled)`.
pub struct Sender<T>(Option<Arc<Mutex<Slot<T>>>>);

/// Sisi penerima [`oneshot`].
pub struct Receiver<T>(Arc<Mutex<Slot<T>>>);

/// Pengirim di-drop tanpa mengirim nilai.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Canceled;

impl fmt::Display for Canceled {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("operasi dibatalkan")
    }
}

impl std::error::Error for Canceled {}

impl<T> Sender<T> {
    /// Kirim nilai. Bila penerima sudah di-drop (task dibatalkan), nilai
    /// langsung dibuang tanpa membangunkan executor.
    pub fn send(mut self, value: T) {
        if self.is_canceled() {
            return;
        }
        if let Some(slot) = self.0.take() {
            let w = {
                let mut s = slot.lock().unwrap_or_else(|e| e.into_inner());
                s.value = Some(value);
                s.waker.take()
            };
            if let Some(w) = w {
                w.wake();
            }
        }
    }

    /// `true` bila penerima sudah di-drop (hasil tidak lagi dibutuhkan).
    pub fn is_canceled(&self) -> bool {
        self.0.as_ref().is_none_or(|s| Arc::strong_count(s) == 1)
    }
}

impl<T> Drop for Sender<T> {
    fn drop(&mut self) {
        if let Some(slot) = self.0.take() {
            let w = {
                let mut s = slot.lock().unwrap_or_else(|e| e.into_inner());
                s.closed = true;
                s.waker.take()
            };
            if let Some(w) = w {
                w.wake();
            }
        }
    }
}

impl<T> Future for Receiver<T> {
    type Output = Result<T, Canceled>;
    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
        let mut s = self.0.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(v) = s.value.take() {
            Poll::Ready(Ok(v))
        } else if s.closed {
            Poll::Ready(Err(Canceled))
        } else {
            s.waker = Some(cx.waker().clone());
            Poll::Pending
        }
    }
}

// ---------------------------------------------------------------------------
// Pembatalan lintas thread
// ---------------------------------------------------------------------------

/// Token pembatalan yang bisa dikirim ke thread pekerja (`Send + Sync`).
///
/// Dipakai untuk meneruskan pembatalan task ([`TaskHandle::abort`], unmount
/// komponen, `Runtime::dispose`) sampai ke pekerjaan yang berjalan di thread
/// lain. Pola umum: future memegang [`CancelToken::drop_guard`], pekerja
/// memegang salinan token. Saat task dibatalkan, future di-drop, guard
/// membatalkan token, dan pekerja berhenti pada pemeriksaan berikutnya.
///
/// ```
/// use transcendence_core::task::CancelToken;
/// use std::time::Duration;
/// let token = CancelToken::new();
/// let t = token.clone();
/// let worker = std::thread::spawn(move || t.wait_timeout(Duration::from_secs(60)));
/// token.cancel();
/// assert!(worker.join().unwrap(), "pekerja bangun karena dibatalkan, bukan timeout");
/// ```
#[derive(Clone, Default)]
pub struct CancelToken(Arc<(Mutex<bool>, std::sync::Condvar)>);

impl CancelToken {
    pub fn new() -> Self {
        Self::default()
    }

    /// Batalkan dan bangunkan semua yang sedang menunggu di
    /// [`wait_timeout`](Self::wait_timeout). Idempoten.
    pub fn cancel(&self) {
        let (m, cv) = &*self.0;
        *m.lock().unwrap_or_else(|e| e.into_inner()) = true;
        cv.notify_all();
    }

    pub fn is_canceled(&self) -> bool {
        *self.0 .0.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Tidur sampai `dur` lewat atau token dibatalkan, mana yang lebih dulu.
    /// Mengembalikan `true` bila dibatalkan.
    pub fn wait_timeout(&self, dur: std::time::Duration) -> bool {
        let (m, cv) = &*self.0;
        let deadline = std::time::Instant::now() + dur;
        let mut canceled = m.lock().unwrap_or_else(|e| e.into_inner());
        while !*canceled {
            let now = std::time::Instant::now();
            if now >= deadline {
                return false;
            }
            canceled = cv
                .wait_timeout(canceled, deadline - now)
                .unwrap_or_else(|e| e.into_inner())
                .0;
        }
        true
    }

    /// Guard yang membatalkan token saat di-drop (mis. saat future yang
    /// memegangnya dibuang oleh `abort`).
    pub fn drop_guard(&self) -> CancelGuard {
        CancelGuard(Some(self.clone()))
    }
}

impl fmt::Debug for CancelToken {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "CancelToken(canceled: {})", self.is_canceled())
    }
}

/// Lihat [`CancelToken::drop_guard`].
#[derive(Debug)]
pub struct CancelGuard(Option<CancelToken>);

impl CancelGuard {
    /// Lepas guard tanpa membatalkan (pekerjaan selesai normal).
    pub fn disarm(mut self) {
        self.0 = None;
    }
}

impl Drop for CancelGuard {
    fn drop(&mut self) {
        if let Some(t) = self.0.take() {
            t.cancel();
        }
    }
}
