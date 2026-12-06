//! Jam monoton untuk diagnostik, dalam **milidetik** (`f64`). Di target native
//! memakai `std::time::Instant`; di wasm32 `Instant` tidak tersedia, jadi
//! renderer web memasang `performance.now()` lewat [`set_clock`]. Tanpa sumber
//! waktu, [`now_ms`] mengembalikan `None` dan diagnostik berbasis waktu
//! dilewati.
//!
//! [`now_ms`] dijamin tidak pernah mundur di satu thread: nilai sumber yang
//! lebih kecil dari pembacaan sebelumnya (jam sistem diubah, sumber kustom
//! yang salah) diganti pembacaan sebelumnya, dan nilai yang bukan bilangan
//! hingga (`NaN`, `±∞`) diabaikan. Jangan memasang `Date.now()`: nilainya
//! mengikuti jam dinding dan bisa melompat.

use std::cell::Cell;

thread_local! {
    static CLOCK: Cell<Option<fn() -> f64>> = const { Cell::new(None) };
    /// Pembacaan terakhir yang dikembalikan `now_ms` (penjaga monoton).
    static LAST: Cell<Option<f64>> = const { Cell::new(None) };
}

/// Pasang sumber waktu (milidetik dari titik acuan tetap, mis.
/// `performance.now()`). Dipakai renderer web.
pub fn set_clock(f: fn() -> f64) {
    CLOCK.with(|c| c.set(Some(f)));
}

fn raw() -> Option<f64> {
    if let Some(f) = CLOCK.with(Cell::get) {
        return Some(f());
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        use std::sync::OnceLock;
        static START: OnceLock<std::time::Instant> = OnceLock::new();
        let start = START.get_or_init(std::time::Instant::now);
        Some(start.elapsed().as_secs_f64() * 1000.0)
    }
    #[cfg(target_arch = "wasm32")]
    {
        None
    }
}

/// Waktu sekarang dalam milidetik sejak titik acuan yang tetap, bila ada.
/// Tidak pernah lebih kecil dari pembacaan sebelumnya di thread yang sama.
pub fn now_ms() -> Option<f64> {
    let last = LAST.with(Cell::get);
    let t = match raw() {
        Some(t) if t.is_finite() => match last {
            Some(l) if t < l => l,
            _ => t,
        },
        _ => return last,
    };
    LAST.with(|c| c.set(Some(t)));
    Some(t)
}
