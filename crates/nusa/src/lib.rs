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
//!             view! {
//!                 <div>
//!                     <h1>"Nilai: " {count.get()}</h1>
//!                     <button on:click={move || c.update(|n| *n += 1)}>"+1"</button>
//!                 </div>
//!             }
//!         }
//!     });
//! }
//! ```
//!
//! Backend dipilih otomatis berdasarkan target kompilasi:
//!
//! | Target                         | Backend                              |
//! |--------------------------------|--------------------------------------|
//! | `wasm32-unknown-unknown`       | `nusa-web` (DOM browser)             |
//! | Windows / macOS / Linux        | `nusa-native` (jendela + webview)    |
//! | Android / iOS                  | `nusa-native` (layar penuh)          |

pub use nusa_core::*;
pub use nusa_macros::view;

#[cfg(target_arch = "wasm32")]
pub use nusa_web as backend;

#[cfg(not(target_arch = "wasm32"))]
pub use nusa_native as backend;

/// Jalankan aplikasi di platform tempat kode dikompilasi.
///
/// * `setup` dipanggil **sekali** untuk membuat state (`Signal`), timer,
///   dan task awal.
/// * Fungsi yang dikembalikannya dipanggil setiap kali state berubah dan
///   harus mengembalikan seluruh pohon UI. Nusa yang menghitung perbedaannya.
pub fn launch<R>(config: Config, setup: impl FnOnce() -> R)
where
    R: FnMut() -> Node + 'static,
{
    backend::launch(config, setup)
}

/// Waktu.
pub mod time {
    /// Tunggu tanpa memblokir UI. Gunakan di dalam [`crate::spawn`].
    pub async fn sleep(ms: u32) {
        crate::backend::sleep(ms).await
    }
}

/// Klien HTTP lintas platform.
///
/// ```no_run
/// # use nusa::prelude::*;
/// let hasil = Signal::new(String::from("Memuat..."));
/// let h = hasil.clone();
/// spawn(async move {
///     match nusa::http::get("https://api.example.com/data").await {
///         Ok(r) if r.ok() => h.set(r.body),
///         Ok(r) => h.set(format!("HTTP {}", r.status)),
///         Err(e) => h.set(format!("Gagal: {e}")),
///     }
/// });
/// ```
pub mod http {
    pub use nusa_core::http::{
        Error, ErrorKind, Request, Response, DEFAULT_MAX_RESPONSE_BYTES, DEFAULT_TIMEOUT,
    };

    /// Kirim permintaan apa pun. Lihat [`Request::timeout`] dan
    /// [`Request::max_response_bytes`] untuk batas per permintaan.
    pub async fn send(req: Request) -> Result<Response, Error> {
        crate::backend::fetch(req).await
    }

    pub async fn get(url: &str) -> Result<Response, Error> {
        send(Request::new("GET", url)).await
    }

    /// POST dengan isi JSON (string JSON yang sudah jadi).
    pub async fn post_json(url: &str, json: &str) -> Result<Response, Error> {
        send(
            Request::new("POST", url)
                .header("Content-Type", "application/json")
                .body(json),
        )
        .await
    }
}

/// Fitur perangkat lewat Web API (ADR-008); dukungan dan izin diperiksa
/// saat runtime dengan [`device::capabilities`] dan [`device::permission`].
/// Untuk Web API lain (kamera, sensor, audio) gunakan [`nusa_core::js::eval`].
pub mod device {
    pub use nusa_core::device::*;

    /// `"web"`, `"windows"`, `"macos"`, `"linux"`, `"android"`, atau `"ios"`.
    pub fn platform() -> &'static str {
        if cfg!(target_arch = "wasm32") {
            "web"
        } else if cfg!(target_os = "android") {
            "android"
        } else if cfg!(target_os = "ios") {
            "ios"
        } else if cfg!(target_os = "windows") {
            "windows"
        } else if cfg!(target_os = "macos") {
            "macos"
        } else {
            "linux"
        }
    }

    /// Buka URL di browser sistem (desktop) atau tab baru (web). Hanya
    /// `http`, `https`, `mailto` (ADR-008).
    pub fn open_url(url: &str) -> Result<(), String> {
        crate::backend::open_url(url)
    }
}

/// Impor semua yang biasa dibutuhkan: `use nusa::prelude::*;`
pub mod prelude {
    pub use nusa_core::prelude::*;
    pub use nusa_macros::view;
}
