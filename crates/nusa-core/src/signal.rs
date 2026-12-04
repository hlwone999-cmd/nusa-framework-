//! Sinyal reaktif: wadah state yang, ketika diubah, menandai UI perlu dirender ulang.

use std::cell::{Cell, RefCell};
use std::fmt;
use std::rc::{Rc, Weak};

/// Flag "perlu render ulang" milik satu runtime.
pub(crate) type ScopeFlag = Rc<Cell<bool>>;

thread_local! {
    /// Scope runtime yang sedang aktif (selama setup, render, atau event handler).
    static CURRENT_SCOPE: RefCell<Option<ScopeFlag>> = const { RefCell::new(None) };
    /// Dinaikkan oleh sinyal yang tidak terikat runtime mana pun.
    static DETACHED_EPOCH: Cell<u64> = const { Cell::new(0) };
}

/// Tandai bahwa state berubah dan **semua** runtime di thread ini perlu dirender ulang.
pub fn mark_dirty() {
    DETACHED_EPOCH.with(|e| e.set(e.get().wrapping_add(1)));
}

pub(crate) fn detached_epoch() -> u64 {
    DETACHED_EPOCH.with(|e| e.get())
}

/// Jalankan `f` dengan `scope` sebagai scope aktif (bisa bersarang).
pub(crate) fn with_scope<R>(scope: &ScopeFlag, f: impl FnOnce() -> R) -> R {
    struct Restore(Option<ScopeFlag>);
    impl Drop for Restore {
        fn drop(&mut self) {
            let prev = self.0.take();
            CURRENT_SCOPE.with(|c| *c.borrow_mut() = prev);
        }
    }
    let prev = CURRENT_SCOPE.with(|c| c.borrow_mut().replace(scope.clone()));
    let _restore = Restore(prev);
    f()
}

/// Error ketika sinyal diubah saat nilainya sedang dipinjam.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SignalBusy;

impl fmt::Display for SignalBusy {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("sinyal sedang dipinjam")
    }
}

impl std::error::Error for SignalBusy {}

const BUSY_WRITE: &str = "Nusa: sinyal diubah (set/update) ketika nilainya sedang dibaca, \
mis. di dalam closure `Signal::with` atau `Signal::update` milik sinyal yang sama. \
Selesaikan pembacaan dulu, atau gunakan `try_set`/`try_update` untuk menangani kasus ini.";
const BUSY_READ: &str = "Nusa: sinyal dibaca (get/with) di dalam closure `Signal::update` \
milik sinyal yang sama. Gunakan nilai `&mut T` yang diberikan ke closure.";

/// State reaktif. Murah untuk di-`clone` (berbagi data yang sama), sehingga
/// bisa dipindahkan ke dalam closure event handler.
///
/// Sinyal yang dibuat di dalam fungsi setup/render sebuah aplikasi terikat
/// ke runtime aplikasi itu: mengubahnya hanya merender ulang aplikasi tersebut.
/// Sinyal yang dibuat di luar aplikasi merender ulang semua aplikasi di thread.
///
/// ```
/// use nusa_core::Signal;
/// let count = Signal::new(0);
/// let c = count.clone();
/// c.update(|n| *n += 1);
/// assert_eq!(count.get(), 1);
/// ```
pub struct Signal<T> {
    value: Rc<RefCell<T>>,
    owner: Option<Weak<Cell<bool>>>,
}

impl<T> Clone for Signal<T> {
    fn clone(&self) -> Self {
        Signal {
            value: self.value.clone(),
            owner: self.owner.clone(),
        }
    }
}

impl<T> Signal<T> {
    pub fn new(value: T) -> Self {
        let owner = CURRENT_SCOPE.with(|c| c.borrow().as_ref().map(Rc::downgrade));
        Signal {
            value: Rc::new(RefCell::new(value)),
            owner,
        }
    }

    fn notify(&self) {
        match &self.owner {
            Some(w) => {
                if let Some(flag) = w.upgrade() {
                    flag.set(true);
                }
            }
            None => mark_dirty(),
        }
    }

    /// Ganti nilai dan jadwalkan render ulang.
    ///
    /// # Panics
    /// Bila nilai sinyal ini sedang dipinjam (lihat [`Signal::try_set`]).
    pub fn set(&self, value: T) {
        self.try_set(value)
            .unwrap_or_else(|_| panic!("{BUSY_WRITE}"))
    }

    /// Seperti [`Signal::set`], tetapi mengembalikan `Err` alih-alih panic.
    pub fn try_set(&self, value: T) -> Result<(), SignalBusy> {
        *self.value.try_borrow_mut().map_err(|_| SignalBusy)? = value;
        self.notify();
        Ok(())
    }

    /// Ubah nilai di tempat dan jadwalkan render ulang.
    ///
    /// # Panics
    /// Bila nilai sinyal ini sedang dipinjam (lihat [`Signal::try_update`]).
    pub fn update(&self, f: impl FnOnce(&mut T)) {
        self.try_update(f)
            .unwrap_or_else(|_| panic!("{BUSY_WRITE}"))
    }

    /// Seperti [`Signal::update`], tetapi mengembalikan `Err` alih-alih panic.
    pub fn try_update(&self, f: impl FnOnce(&mut T)) -> Result<(), SignalBusy> {
        f(&mut *self.value.try_borrow_mut().map_err(|_| SignalBusy)?);
        self.notify();
        Ok(())
    }

    /// Baca nilai lewat referensi tanpa meng-clone.
    ///
    /// # Panics
    /// Bila dipanggil di dalam `update` milik sinyal yang sama.
    pub fn with<R>(&self, f: impl FnOnce(&T) -> R) -> R {
        f(&self
            .value
            .try_borrow()
            .unwrap_or_else(|_| panic!("{BUSY_READ}")))
    }
}

impl<T: Clone> Signal<T> {
    pub fn get(&self) -> T {
        self.with(T::clone)
    }
}

impl<T: Default> Default for Signal<T> {
    fn default() -> Self {
        Signal::new(T::default())
    }
}

impl<T: fmt::Debug> fmt::Debug for Signal<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.value.try_borrow() {
            Ok(v) => f.debug_tuple("Signal").field(&*v).finish(),
            Err(_) => f.write_str("Signal(<dipinjam>)"),
        }
    }
}

/// Timer terdaftar: (interval ms, callback).
pub type Timer = (u32, Rc<dyn Fn()>);

thread_local! {
    static TIMERS: std::cell::RefCell<Vec<Timer>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// Jalankan `f` setiap `ms` milidetik. Panggil di dalam fungsi *setup*
/// aplikasi (sebelum render pertama); renderer platform yang menjadwalkannya.
pub fn interval(ms: u32, f: impl Fn() + 'static) {
    TIMERS.with(|t| t.borrow_mut().push((ms, Rc::new(f))));
}

/// Ambil timer yang didaftarkan lewat [`interval`]. Dipakai renderer platform.
pub fn take_intervals() -> Vec<Timer> {
    TIMERS.with(|t| std::mem::take(&mut *t.borrow_mut()))
}
