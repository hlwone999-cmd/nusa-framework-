//! Executor async kecil yang berjalan di thread UI.
//!
//! Task boleh memegang `Signal` (tidak perlu `Send`). Renderer platform
//! memasang "notifier" yang membangunkan thread UI, lalu memanggil
//! [`run_ready`] dan merender ulang bila ada state yang berubah.

use std::cell::RefCell;
use std::collections::HashMap;
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll, Wake, Waker};

type Task = Pin<Box<dyn Future<Output = ()>>>;
type Notify = Arc<dyn Fn() + Send + Sync>;

#[derive(Default)]
struct Shared {
    ready: Mutex<Vec<u64>>,
    notify: Mutex<Option<Notify>>,
}

impl Shared {
    fn wake(&self, id: u64) {
        self.ready.lock().unwrap().push(id);
        let n = self.notify.lock().unwrap().clone();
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

#[derive(Default)]
struct Executor {
    tasks: HashMap<u64, Task>,
    next: u64,
}

thread_local! {
    static EXEC: RefCell<Executor> = RefCell::new(Executor::default());
    static SHARED: Arc<Shared> = Arc::new(Shared::default());
}

/// Jalankan future di thread UI. State yang diubah di dalamnya otomatis
/// memicu render ulang.
///
/// ```no_run
/// # use nusa_core::prelude::*;
/// let data = Signal::new(String::new());
/// let d = data.clone();
/// spawn(async move {
///     // let teks = nusa::http::get("https://...").await;
///     d.set("selesai".into());
/// });
/// ```
pub fn spawn(fut: impl Future<Output = ()> + 'static) {
    let id = EXEC.with(|e| {
        let mut e = e.borrow_mut();
        e.next += 1;
        let id = e.next;
        e.tasks.insert(id, Box::pin(fut));
        id
    });
    SHARED.with(|s| s.wake(id));
}

/// Dipakai renderer: fungsi yang membangunkan thread UI (boleh dipanggil
/// dari thread lain).
pub fn set_notifier(f: impl Fn() + Send + Sync + 'static) {
    SHARED.with(|s| *s.notify.lock().unwrap() = Some(Arc::new(f)));
}

/// Dipakai renderer: poll semua task yang siap. Mengembalikan `true` bila
/// ada task yang dijalankan.
pub fn run_ready() -> bool {
    let shared = SHARED.with(|s| s.clone());
    let mut ran = false;
    loop {
        let ids: Vec<u64> = std::mem::take(&mut *shared.ready.lock().unwrap());
        if ids.is_empty() {
            return ran;
        }
        for id in ids {
            let Some(mut task) = EXEC.with(|e| e.borrow_mut().tasks.remove(&id)) else {
                continue;
            };
            ran = true;
            let waker = Waker::from(Arc::new(TaskWaker {
                id,
                shared: shared.clone(),
            }));
            if task
                .as_mut()
                .poll(&mut Context::from_waker(&waker))
                .is_pending()
            {
                EXEC.with(|e| e.borrow_mut().tasks.insert(id, task));
            }
        }
    }
}

/// Kanal satu kali: dipakai untuk menyerahkan hasil dari thread lain
/// (mis. permintaan HTTP) ke task async.
pub fn oneshot<T>() -> (Sender<T>, Receiver<T>) {
    let s = Arc::new(Mutex::new(Slot {
        value: None,
        waker: None,
    }));
    (Sender(s.clone()), Receiver(s))
}

struct Slot<T> {
    value: Option<T>,
    waker: Option<Waker>,
}

pub struct Sender<T>(Arc<Mutex<Slot<T>>>);
pub struct Receiver<T>(Arc<Mutex<Slot<T>>>);

impl<T> Sender<T> {
    pub fn send(self, value: T) {
        let w = {
            let mut s = self.0.lock().unwrap();
            s.value = Some(value);
            s.waker.take()
        };
        if let Some(w) = w {
            w.wake();
        }
    }
}

impl<T> Future for Receiver<T> {
    type Output = T;
    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<T> {
        let mut s = self.0.lock().unwrap();
        match s.value.take() {
            Some(v) => Poll::Ready(v),
            None => {
                s.waker = Some(cx.waker().clone());
                Poll::Pending
            }
        }
    }
}
