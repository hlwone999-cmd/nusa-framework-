//! # Nusa
//!
//! Framework UI untuk Rust: satu basis kode untuk **web**, **Android**, **iOS**,
//! dan **desktop** (Windows, macOS, Linux).
//!
//! ```no_run
//! use nusa::prelude::*;
//!
//! fn main() {
//!     nusa::launch(Config::new("Penghitung"), || {
//!         let count = Signal::new(0);           // setup: dijalankan sekali
//!         move || {                             // render: dijalankan tiap state berubah
//!             let c = count.clone();
//!             div()
//!                 .child(h1().child(format!("Nilai: {}", count.get())))
//!                 .child(button().child("+1").on_click(move || c.update(|n| *n += 1)))
//!                 .into()
//!         }
//!     });
//! }
//! ```
//!
//! Backend dipilih otomatis berdasarkan target kompilasi:
//!
//! | Target                         | Backend                              |
//! |--------------------------------|--------------------------------------|
//! | `wasm32-unknown-unknown`       | [`nusa-web`] (DOM browser)           |
//! | Windows / macOS / Linux        | [`nusa-native`] (jendela + webview)  |
//! | Android / iOS                  | [`nusa-native`] (layar penuh)        |

pub use nusa_core::*;

#[cfg(target_arch = "wasm32")]
pub use nusa_web as backend;

#[cfg(not(target_arch = "wasm32"))]
pub use nusa_native as backend;

/// Jalankan aplikasi di platform tempat kode dikompilasi.
///
/// * `setup` dipanggil **sekali** untuk membuat state (`Signal`) dan timer.
/// * Fungsi yang dikembalikannya dipanggil setiap kali state berubah dan
///   harus mengembalikan seluruh pohon UI. Nusa yang menghitung perbedaannya.
pub fn launch<R>(config: Config, setup: impl FnOnce() -> R)
where
    R: FnMut() -> Node + 'static,
{
    backend::launch(config, setup)
}
