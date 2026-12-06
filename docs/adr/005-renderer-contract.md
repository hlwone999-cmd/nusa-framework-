# ADR-005: Kontrak renderer

Status: **Accepted** (Fase 3, 2026-12-06). Versi sebelumnya (Proposed) menunda trait
sampai ada renderer ketiga; Fase 3 menambahkan renderer ketiga itu (`TestRenderer`).

## Konteks

Web dan native menduplikasi alur mount → patch → event → `after_apply`, dengan
perbedaan halus (native menunda `on_mount` sampai halaman mengirim `ready`, web
menjadwalkan giliran berikutnya bila masih ada pekerjaan). Uji aplikasi utuh hanya
mungkin lewat browser atau webview.

## Keputusan

`nusa_core::renderer`:

```rust
pub trait Renderer {
    fn apply(&self, patches: &[Patch]) -> Result<(), RenderError>;
    fn dispose(&self) {}
}
pub struct Driver<R: Renderer> { /* RefCell<Runtime>, renderer, ready, disposed */ }
pub enum Incoming { Handled, JsError(String), Open(String), Rejected(EventError) }
```

| Aspek | Kontrak |
|---|---|
| Ownership | `Driver` memiliki `Runtime` dan renderer; renderer memiliki node target. Node `0` adalah akar milik renderer. |
| Thread | Satu thread UI; `Driver`/`Runtime` `!Send`. |
| Node ID | Dibuat oleh `CreateElement`/`CreateText`; boleh dipakai ulang setelah `Remove` di batch berikutnya (ADR-003). |
| Urutan | Patch diterapkan berurutan; perintah (`Navigate`, `Go`, `Eval`) di posisinya. |
| Atomisitas | **Tidak atomik**: patch gagal dilewati, sisanya tetap diterapkan; jumlahnya dilaporkan lewat `RenderError` → `diag::error`. Rollback DOM tidak realistis di browser, dan satu node rusak tidak boleh membekukan UI. |
| Re-entrancy | `apply(&self)`; runtime **tidak** dipinjam selama `apply`, jadi event yang dipicu sinkron oleh target (mis. `focus`) langsung diproses. Event yang tiba saat runtime sedang dipinjam (dari dalam handler) diabaikan dengan `warn_once`. |
| Event | Pesan wire `id␟nama␟checked␟key␟value` → `Driver::receive` (`wire::parse_event`, ADR-014). `js-error` dan `open` dikembalikan sebagai `Incoming` karena penanganannya khas platform. |
| Kesiapan | `Driver::new` = target langsung siap (web, tes). `.wait_for_ready()` = `on_mount` ditunda sampai event `ready` (native: patch awal disisipkan ke HTML lewat `initial_patches`). Sebelum siap, `update` memakai `Runtime::update_before_ready` (tanpa hook). |
| Error recovery | Pesan rusak → `Incoming::Rejected` + diagnostik + task yang menunggu `eval` dijalankan. Error JS → `Incoming::JsError`. |
| Dispose | `Driver::dispose`: cleanup komponen selagi target ada, lalu `Renderer::dispose` tepat sekali; juga saat `Drop`. Setelahnya tidak ada `apply`. |

Implementasi: `DomRenderer` (nusa-web), `WebviewRenderer` (nusa-native),
`TestRenderer` (nusa-core `testing`, DOM di memori). `TestApp` membungkus
`TestRenderer` dengan API uji: `click`, `input`, `check`, `key` (event menggelembung ke
induk), `navigate`/`back`/`forward`, `html`/`text`/`attr`/`exists`, `on_eval`.

## Konsekuensi

* Perbaikan yang jatuh dari penyatuan: `on_mount` native tidak lagi bisa berjalan
  sebelum `ready` lewat jalur `Wake` awal.
* Trait tidak dipisah ke crate sendiri (handoff 4.1): tetap di `nusa-core`.
* Status **Experimental** (ADR-010): bentuk trait boleh berubah sebelum 1.0.
