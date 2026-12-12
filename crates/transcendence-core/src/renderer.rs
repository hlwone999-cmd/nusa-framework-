//! Kontrak renderer (ADR-005).
//!
//! Renderer menerapkan [`Patch`] ke target nyata (DOM browser, webview native,
//! atau DOM di memori untuk tes) dan meneruskan event kembali sebagai pesan
//! wire (`id␟nama␟checked␟key␟value`, ADR-014). [`Driver`] memegang
//! [`Runtime`] dan menjalankan alur yang sama untuk semua renderer:
//!
//! ```text
//! mount ──► apply(patch awal) ──► after_apply (on_mount)
//! pesan ──► receive ──► dispatch ──► apply ──► after_apply
//! task/timer ──► run_tasks / update ──► apply ──► after_apply
//! tutup ──► dispose (cleanup komponen, lalu Renderer::dispose)
//! ```
//!
//! # Kontrak
//!
//! * **Thread:** semua pemanggilan terjadi di satu thread UI (`Driver` dan
//!   `Runtime` bersifat `!Send`).
//! * **Node ID:** `0` adalah akar milik renderer; ID lain dibuat oleh
//!   `CreateElement`/`CreateText` dan boleh dipakai ulang setelah `Remove`
//!   pada batch berikutnya (ADR-003).
//! * **Urutan:** patch diterapkan berurutan dalam satu batch; perintah
//!   (`Navigate`, `Go`, `Eval`) diterapkan di posisinya.
//! * **Tidak atomik:** patch yang gagal dilewati dan sisanya tetap diterapkan;
//!   renderer melaporkan jumlahnya lewat [`RenderError`] dan `Driver`
//!   meneruskannya ke `diag::error`. Satu kesalahan tidak menghentikan UI.
//! * **Re-entrancy:** `apply` menerima `&self`. Event yang dipicu sinkron oleh
//!   target selama `apply` (mis. `focus`) boleh langsung masuk ke
//!   [`Driver::receive`]: runtime tidak sedang dipinjam saat `apply` berjalan.
//! * **Event sistem** (node 0): `ready` (patch awal sudah tampil), `route`,
//!   `eval`, `js-error`, `open`. Dua yang terakhir dikembalikan ke renderer
//!   lewat [`Incoming`] karena penanganannya khas platform.

use std::cell::{Cell, RefCell};
use std::fmt;

use crate::node::Event;
use crate::runtime::{NodeId, Patch, Runtime};
use crate::wire::{self, EventError};

/// Kegagalan menerapkan patch.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RenderError {
    /// Jumlah patch yang gagal (dilewati).
    pub failed: usize,
    pub message: String,
}

impl RenderError {
    pub fn new(failed: usize, message: impl Into<String>) -> Self {
        RenderError {
            failed,
            message: message.into(),
        }
    }
}

impl fmt::Display for RenderError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{} patch gagal diterapkan: {}",
            self.failed, self.message
        )
    }
}

impl std::error::Error for RenderError {}

/// Target patch. Lihat dokumentasi modul untuk kontraknya.
pub trait Renderer {
    /// Terapkan satu batch patch secara berurutan.
    fn apply(&self, patches: &[Patch]) -> Result<(), RenderError>;

    /// Lepas sumber daya renderer (node, pendengar, closure). Dipanggil sekali
    /// oleh [`Driver::dispose`] setelah cleanup komponen selesai.
    fn dispose(&self) {}
}

/// Hasil [`Driver::receive`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Incoming {
    /// Event diteruskan ke runtime.
    Handled,
    /// Error JavaScript dari halaman (renderer yang memutuskan cara
    /// melaporkannya).
    JsError(String),
    /// Permintaan membuka tautan eksternal (renderer native: `open_url`).
    Open(String),
    /// Pesan ditolak decoder ([`wire::parse_event`]); sudah dilaporkan.
    Rejected(EventError),
}

/// Penggerak bersama renderer: menghubungkan [`Runtime`] dengan
/// [`Renderer`].
pub struct Driver<R: Renderer> {
    runtime: RefCell<Runtime>,
    renderer: R,
    ready: Cell<bool>,
    disposed: Cell<bool>,
    /// Runtime gagal karena panic (fail-fast, D4/ADR-004): pekerjaan
    /// selanjutnya ditolak dengan pesan terstruktur — bukan zombie diam-diam.
    failed: Cell<bool>,
    /// Pesan panic pertama yang membuat runtime gagal.
    panic_msg: RefCell<Option<String>>,
}

/// Teks payload panic untuk diagnostik terstruktur.
fn panic_text(p: &Box<dyn std::any::Any + Send>) -> String {
    p.downcast_ref::<&str>()
        .map(|s| (*s).to_string())
        .or_else(|| p.downcast_ref::<String>().cloned())
        .unwrap_or_else(|| "pesan panic tidak diketahui".to_string())
}

impl<R: Renderer> Driver<R> {
    /// Driver yang langsung menganggap target siap (browser, tes).
    pub fn new(runtime: Runtime, renderer: R) -> Self {
        Driver {
            runtime: RefCell::new(runtime),
            renderer,
            ready: Cell::new(true),
            disposed: Cell::new(false),
            failed: Cell::new(false),
            panic_msg: RefCell::new(None),
        }
    }

    /// Tunda hook `on_mount` sampai target mengirim event sistem `ready`
    /// (webview native: patch awal disisipkan ke HTML halaman).
    pub fn wait_for_ready(self) -> Self {
        self.ready.set(false);
        self
    }

    pub fn renderer(&self) -> &R {
        &self.renderer
    }

    pub fn is_ready(&self) -> bool {
        self.ready.get()
    }

    /// Runtime gagal karena panic (kebijakan fail-fast, D4/ADR-004)?
    pub fn is_failed(&self) -> bool {
        self.failed.get()
    }

    /// Pesan panic pertama yang membuat runtime gagal (`None` bila sehat).
    pub fn panic_message(&self) -> Option<String> {
        self.panic_msg.borrow().clone()
    }

    pub fn is_disposed(&self) -> bool {
        self.disposed.get()
    }

    /// Patch awal tanpa menerapkannya (renderer yang menyisipkannya sendiri,
    /// mis. ke HTML halaman native).
    pub fn initial_patches(&self) -> Vec<Patch> {
        self.runtime.borrow_mut().mount()
    }

    /// Pasang aplikasi: terapkan patch awal.
    pub fn mount(&self) {
        self.cycle("mount", Runtime::mount);
    }

    /// Terima satu pesan wire dari target.
    pub fn receive(&self, msg: &str) -> Incoming {
        match wire::parse_event(msg) {
            Ok((0, ev)) if ev.name == "js-error" => Incoming::JsError(ev.value),
            Ok((0, ev)) if ev.name == "open" => Incoming::Open(ev.value),
            Ok((0, ev)) if ev.name == "ready" => {
                self.ready.set(true);
                self.dispatch(0, ev);
                Incoming::Handled
            }
            Ok((id, ev)) => {
                self.dispatch(id, ev);
                Incoming::Handled
            }
            Err(e) => {
                wire::report_event_error(&e);
                // Hasil js::eval yang ditolak digagalkan di registry runtime
                // (KB-05/R7: registry per runtime, bukan per thread) supaya
                // task yang menunggunya tidak menggantung selamanya.
                if let Some(id) = e.eval_id {
                    if let Ok(mut rt) = self.runtime.try_borrow_mut() {
                        if let Some(tx) = rt.js_eval_take(id) {
                            tx.send(Err(e.reason.to_string()));
                        }
                    }
                }
                self.run_tasks();
                Incoming::Rejected(e)
            }
        }
    }

    /// Teruskan event yang sudah diurai.
    pub fn dispatch(&self, id: NodeId, event: Event) {
        self.cycle("event", |rt| rt.dispatch(id, event));
    }

    /// Render ulang komponen yang kotor dan kirim perintah tertunda.
    pub fn update(&self) {
        if self.ready.get() {
            self.cycle("update", Runtime::update_if_dirty);
        } else {
            self.cycle("update", Runtime::update_before_ready);
        }
    }

    /// Jalankan task yang siap (dengan anggaran executor), lalu update.
    pub fn run_tasks(&self) {
        crate::task::run_ready();
        self.update();
    }

    /// Masih ada render, perintah, atau hook `on_mount` yang menunggu?
    /// Renderer menjadwalkan [`update`](Driver::update) lagi bila `true`.
    pub fn has_pending_work(&self) -> bool {
        self.runtime
            .try_borrow()
            .is_ok_and(|rt| rt.has_pending_work())
    }

    /// Akses langsung ke runtime (mis. untuk statistik). `None` bila sedang
    /// dipinjam (dipanggil dari dalam handler).
    pub fn with_runtime<T>(&self, f: impl FnOnce(&mut Runtime) -> T) -> Option<T> {
        self.runtime.try_borrow_mut().ok().map(|mut rt| f(&mut rt))
    }

    /// Lepas aplikasi: cleanup komponen (selagi target masih ada), lalu
    /// [`Renderer::dispose`]. Aman dipanggil berkali-kali.
    pub fn dispose(&self) {
        if self.disposed.replace(true) {
            return;
        }
        if let Ok(mut rt) = self.runtime.try_borrow_mut() {
            rt.dispose();
        }
        self.renderer.dispose();
    }

    fn apply(&self, patches: &[Patch]) {
        if patches.is_empty() {
            return;
        }
        if let Err(e) = self.renderer.apply(patches) {
            crate::diag::error(e.to_string());
        }
    }

    /// Satu siklus: hitung patch (runtime dipinjam), terapkan (runtime
    /// dilepas), lalu jalankan hook `on_mount` bila target siap. Panic di
    /// render/handler ditangkap: diagnostik terstruktur dicatat, runtime
    /// ditandai gagal, lalu panic diteruskan ke pemanggil (fail-fast,
    /// D4/ADR-004). Setelah gagal, semua pekerjaan ditolak dengan pesan —
    /// bukan zombie diam-diam. `what` menamai konteks untuk diagnostik.
    fn cycle(&self, what: &str, f: impl FnOnce(&mut Runtime) -> Vec<Patch>) {
        if self.disposed.get() {
            return;
        }
        if self.failed.get() {
            crate::diag::error_once(
                "runtime gagal (panic sebelumnya) — pekerjaan diabaikan (fail-fast, D4/ADR-004)",
            );
            return;
        }
        let patches = match self.runtime.try_borrow_mut() {
            Ok(mut rt) => {
                let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| f(&mut rt)));
                if let Err(p) = result {
                    let msg = panic_text(&p);
                    self.failed.set(true);
                    *self.panic_msg.borrow_mut() = Some(msg.clone());
                    crate::diag::error(format!(
                        "PANIC di {what}: {msg}; runtime gagal — fail-fast (D4/ADR-004)"
                    ));
                    std::panic::resume_unwind(p);
                }
                result.unwrap_or_default()
            }
            Err(_) => {
                crate::diag::warn_once(
                    "event diterima saat runtime sibuk (dipicu sinkron dari handler); diabaikan",
                );
                return;
            }
        };
        self.apply(&patches);
        if self.ready.get() && !self.disposed.get() {
            if let Ok(mut rt) = self.runtime.try_borrow_mut() {
                rt.after_apply();
            }
        }
    }
}

impl<R: Renderer> Drop for Driver<R> {
    fn drop(&mut self) {
        self.dispose();
    }
}
