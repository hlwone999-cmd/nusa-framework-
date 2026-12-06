//! Jam monoton untuk diagnostik (milidetik). Di target native memakai
//! `std::time::Instant`; di wasm32 `Instant` tidak tersedia, jadi renderer web
//! memasang sumber waktu lewat [`set_clock`]. Tanpa sumber waktu, [`now_ms`]
//! mengembalikan `None` dan diagnostik berbasis waktu dilewati.

use std::cell::Cell;

thread_local! {
    static CLOCK: Cell<Option<fn() -> f64>> = const { Cell::new(None) };
}

/// Pasang sumber waktu (milidetik, monoton). Dipakai renderer web.
pub fn set_clock(f: fn() -> f64) {
    CLOCK.with(|c| c.set(Some(f)));
}

/// Waktu sekarang dalam milidetik sejak titik acuan yang tetap, bila ada.
pub fn now_ms() -> Option<f64> {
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
