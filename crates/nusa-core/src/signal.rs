//! Sinyal reaktif: wadah state yang, ketika diubah, menandai UI perlu dirender ulang.

use std::cell::{Cell, RefCell};
use std::fmt;
use std::rc::Rc;

thread_local! {
    static DIRTY: Cell<bool> = const { Cell::new(false) };
}

/// Tandai bahwa state berubah dan UI perlu dirender ulang.
pub fn mark_dirty() {
    DIRTY.with(|d| d.set(true));
}

/// Ambil dan reset penanda "kotor". Dipakai oleh [`crate::Runtime`].
pub(crate) fn take_dirty() -> bool {
    DIRTY.with(|d| d.replace(false))
}

/// State reaktif. Murah untuk di-`clone` (berbagi data yang sama), sehingga
/// bisa dipindahkan ke dalam closure event handler.
///
/// ```
/// use nusa_core::Signal;
/// let count = Signal::new(0);
/// let c = count.clone();
/// c.update(|n| *n += 1);
/// assert_eq!(count.get(), 1);
/// ```
pub struct Signal<T>(Rc<RefCell<T>>);

impl<T> Clone for Signal<T> {
    fn clone(&self) -> Self {
        Signal(self.0.clone())
    }
}

impl<T> Signal<T> {
    pub fn new(value: T) -> Self {
        Signal(Rc::new(RefCell::new(value)))
    }

    /// Ganti nilai dan jadwalkan render ulang.
    pub fn set(&self, value: T) {
        *self.0.borrow_mut() = value;
        mark_dirty();
    }

    /// Ubah nilai di tempat dan jadwalkan render ulang.
    pub fn update(&self, f: impl FnOnce(&mut T)) {
        f(&mut self.0.borrow_mut());
        mark_dirty();
    }

    /// Baca nilai lewat referensi tanpa meng-clone.
    pub fn with<R>(&self, f: impl FnOnce(&T) -> R) -> R {
        f(&self.0.borrow())
    }
}

impl<T: Clone> Signal<T> {
    pub fn get(&self) -> T {
        self.0.borrow().clone()
    }
}

impl<T: Default> Default for Signal<T> {
    fn default() -> Self {
        Signal::new(T::default())
    }
}

impl<T: fmt::Debug> fmt::Debug for Signal<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("Signal").field(&*self.0.borrow()).finish()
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
