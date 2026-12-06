//! Sinyal reaktif: wadah state yang, ketika diubah, menandai UI perlu dirender ulang.

use std::cell::RefCell;
use std::fmt;
use std::rc::Rc;

use crate::reactive::Source;

/// Paksa semua runtime di thread ini merender ulang dari akar pada
/// pembaruan berikutnya. Jarang dibutuhkan: perubahan `Signal` sudah dilacak
/// otomatis. Berguna bila UI membaca state di luar sinyal.
pub fn mark_dirty() {
    crate::runtime::mark_all_roots_dirty();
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
/// Membaca sinyal (`get`/`with`) di dalam render komponen, [`computed`], atau
/// [`effect`] menjadikannya dependensi: mengubahnya hanya menjalankan ulang
/// pengamat itu (ADR-011).
///
/// [`computed`]: crate::computed
/// [`effect`]: crate::effect
///
/// ```
/// use transcendence_core::Signal;
/// let count = Signal::new(0);
/// let c = count.clone();
/// c.update(|n| *n += 1);
/// assert_eq!(count.get(), 1);
/// ```
pub struct Signal<T> {
    value: Rc<RefCell<T>>,
    src: Rc<Source>,
}

impl<T> Clone for Signal<T> {
    fn clone(&self) -> Self {
        Signal {
            value: self.value.clone(),
            src: self.src.clone(),
        }
    }
}

impl<T> Signal<T> {
    pub fn new(value: T) -> Self {
        Signal {
            value: Rc::new(RefCell::new(value)),
            src: Source::new(),
        }
    }

    fn notify(&self) {
        self.src.notify();
    }

    /// Jumlah pengamat (komponen/computed/effect) yang bergantung pada sinyal
    /// ini (untuk diagnosis/tes).
    pub fn subscriber_count(&self) -> usize {
        self.src.subscriber_count()
    }

    /// Baca tanpa menjadikan sinyal ini dependensi.
    pub fn with_untracked<R>(&self, f: impl FnOnce(&T) -> R) -> R {
        f(&self
            .value
            .try_borrow()
            .unwrap_or_else(|_| panic!("{BUSY_READ}")))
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
        self.src.track();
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

    /// Seperti [`Signal::get`], tanpa pelacakan dependensi.
    pub fn get_untracked(&self) -> T {
        self.with_untracked(T::clone)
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
