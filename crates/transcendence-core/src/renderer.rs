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
}

impl<R: Renderer> Driver<R> {
    /// Driver yang langsung menganggap target siap (browser, tes).
    pub fn new(runtime: Runtime, renderer: R) -> Self {
        Driver {
            runtime: RefCell::new(runtime),
            renderer,
            ready: Cell::new(true),
            disposed: Cell::new(false),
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
        self.cycle(Runtime::mount);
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
        self.cycle(|rt| rt.dispatch(id, event));
    }

    /// Render ulang komponen yang kotor dan kirim perintah tertunda.
    pub fn update(&self) {
        if self.ready.get() {
            self.cycle(Runtime::update_if_dirty);
        } else {
            self.cycle(Runtime::update_before_ready);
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
    /// dilepas), lalu jalankan hook `on_mount` bila target siap.
    fn cycle(&self, f: impl FnOnce(&mut Runtime) -> Vec<Patch>) {
        if self.disposed.get() {
            return;
        }
        let patches = match self.runtime.try_borrow_mut() {
            Ok(mut rt) => f(&mut rt),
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
