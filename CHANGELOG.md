# Changelog

Format mengikuti [Keep a Changelog](https://keepachangelog.com/id-ID/1.1.0/).
Perubahan yang merusak kompatibilitas ditandai **[breaking]** dan dijelaskan di
[docs/migration.md](docs/migration.md).

## [Unreleased] — Review pra-Fase 4

### Diperbaiki
* Web: jam diagnostik (`clock::now_ms`, durasi poll, `TaskInfo::age_ms`) memakai
  `performance.now()`, bukan `Date.now()`. Mengubah jam sistem tidak lagi memicu
  peringatan "memblokir thread UI" palsu atau umur task negatif.
* `clock::now_ms` tidak pernah mundur di satu thread dan mengabaikan `NaN`/`±∞` dari
  sumber kustom (`set_clock`).

### Ditambahkan
* 4 regression test (161 → 165): jam mundur/`NaN`, satuan ms diagnostik poll lambat,
  umur task saat jam mundur, dan output `render_page` byte-identik dengan Fase 2.
  E2E web: `Date.now` yang melompat tidak memengaruhi diagnostik.

## [Unreleased] — Fase 3: renderer & routing

### Ditambahkan
* Router (ADR-015): `router::{normalize, url, percent_encode, percent_decode, Query,
  Location, path, query, location, replace, back, forward}`; `Router::{redirect, nest,
  guard, layout}`. Riwayat *back*/*forward* di web (history browser) dan native (stack di
  `nusa.js`); redirect dan guard memakai *replace*; pengalihan dibatasi 16 langkah.
* SSR (ADR-016): `ssr::{TrustedCss, TrustedHtml, Page, render_route, try_render_route}`;
  `Page` untuk `lang`, `<meta>` (name/property), CSS, dan HTML `<head>` tepercaya.
* Kontrak renderer (ADR-005): `renderer::{Renderer, RenderError, Driver, Incoming}`;
  `Runtime::update_before_ready`. Renderer uji `testing::{TestRenderer, TestApp,
  TestError}` (diekspor ulang sebagai `nusa::testing`).
* Capability (ADR-008): `device::{DeviceError, DeviceErrorKind, Capability,
  Capabilities, Permission, capabilities, permission}` di `nusa_core::device`
  (diekspor ulang lewat `nusa::device`).
* 30 tes baru (131 → 161): `tests_phase3.rs` 27 (router 10, SSR 3, kontrak renderer 10,
  capability 4) dan 3 doc-test. E2E web: riwayat router, capability dengan izin
  diberi/tidak diberi/API dihapus. E2E desktop: riwayat router.

### Diubah
* **[breaking]** `Patch::Navigate { path }` → `Patch::Navigate { path, replace }`; patch baru
  `Patch::Go { delta }`. Protokol wire versi 3 (`["nav", 0|1, path]`, `["go", 0, delta]`);
  interpreter kustom harus diperbarui.
* **[breaking]** Route dinormalisasi: `/` di akhir dan `/` ganda dibuang, karakter tak-aman
  (spasi, non-ASCII, ...) di-*encode* `%XX`. `router::current()` mengembalikan bentuk itu.
* **[breaking]** `Params::get` mengembalikan nilai yang sudah di-*decode* (`Budi%20S` →
  `Budi S`).
* **[breaking]** `policy::Violation` mendapat varian `UnsafeStyle` dan `Patch` mendapat
  `Go`: `match` lengkap tanpa cabang `_` perlu cabang baru.
* **[breaking]** Atribut `style` dengan `expression(`, `javascript:`, `vbscript:`,
  `-moz-binding`, `behavior:`, `</`, atau `<!--` dibuang (DOM dan SSR;
  `Violation::UnsafeStyle`).
* **[breaking]** `device::{clipboard_write, clipboard_read, notify, geolocation, vibrate}`
  mengembalikan `Result<_, DeviceError>` (sebelumnya `String`). `From<DeviceError> for
  String` tersedia. `vibrate` gagal dengan `Unsupported` bila API tidak ada.
* `nusa::device` kini me-re-export `nusa_core::device` (ditambah `platform` dan
  `open_url`); nama fungsinya sama.
* `nusa-web` dan `nusa-native` memakai `Driver` bersama; `render_page` memakai `Page`
  (output HTML tidak berubah).

### Diperbaiki
* Native: hook `on_mount` tidak lagi bisa berjalan sebelum halaman mengirim `ready`.
* SSR: komponen mewarisi konteks owner pemanggil (sebelumnya `router::current()` di
  dalam komponen SSR membaca route bawaan thread).
* `link` menandai `aktif` berdasarkan path tanpa query dan tanpa `/` di akhir.
* Route web dan native kini string yang sama (browser meng-*encode* `location.hash`).

## [Unreleased] — Fase 2: async & platform bridge

### Ditambahkan
* Executor: `task::POLL_BUDGET` (256 poll per `run_ready`, FIFO), `task::yield_now`,
  `task::snapshot` / `TaskInfo`, `TaskHandle::id`, diagnostik poll lambat
  (`task::SLOW_POLL_MS` = 50 ms, sekali per task). Jam monoton `clock::{now_ms, set_clock}`
  (ADR-013).
* HTTP: `Request::{timeout, max_response_bytes, validate, scheme, effective_timeout,
  effective_max_response_bytes}`, `http::{Error, ErrorKind, DEFAULT_TIMEOUT,
  DEFAULT_MAX_RESPONSE_BYTES, too_large, timed_out}`; diekspor ulang di `nusa::http`.
* IPC: `wire::{parse_event, EventError, report_event_error, MAX_EVENT_BYTES,
  MAX_EVENT_NAME, MAX_ROUTE_LEN, SYSTEM_EVENTS}` (ADR-014). Event sistem `open` dan
  `nusa.externalLinks` di interpreter.
* 26 regression test baru (105 → 131; ditambah 1 yang hanya berjalan tanpa fitur `http`):
  `tests_phase2.rs` (11: executor, HTTP, IPC), `timers.rs` (4), `origin.rs` (2), serta
  HTTP (5) dan storage (4) di `nusa-native`. E2E web: timeout/batas/abort
  HTTP dan kuota `localStorage`. E2E desktop: satu thread timer, navigasi/iframe/popup
  asing diblokir, tautan eksternal ke `open_url`.

### Diubah
* **[breaking]** `nusa::http::{get, post_json, send}` mengembalikan
  `Result<Response, http::Error>` (sebelumnya `Result<Response, String>`).
  `From<http::Error> for String` tersedia.
* **[breaking]** `http::Request` mendapat field publik `timeout` dan
  `max_response_bytes`; literal struct perlu `..Default::default()`.
* **[breaking]** Permintaan HTTP divalidasi sebelum dikirim: skema selain http/https,
  header dengan CR/LF/NUL, dan (native) URL relatif ditolak dengan `InvalidRequest`.
* **[breaking]** `task::run_ready` mem-poll paling banyak 256 task per panggilan; sisanya
  dijadwalkan lewat notifier.
* **[breaking]** `wire::decode_event` kini ketat (lihat ADR-014); event yang tidak sah
  diabaikan dengan diagnostik.
* **[breaking]** Desktop: webview tidak bisa lagi berpindah ke URL lain atau membuka
  jendela baru; klik tautan `http`/`https`/`mailto` dibuka di aplikasi sistem lewat
  `open_url`.
* Desktop: semua interval dilayani satu thread `nusa-timer` dengan coalescing (P7).
* HTTP: timeout bawaan 30 dtk dan batas body 10 MiB di web dan native; web membatalkan
  `fetch` lewat `AbortController` saat task dibatalkan (C16).
* Storage desktop: `fsync` sebelum rename dan `fsync` direktori; file rusak dicadangkan
  ke `storage.tsv.corrupt-<ms>`; file yang tidak bisa dibaca membuat storage
  hanya-baca (`Unavailable`) alih-alih ditimpa.
* Web storage: `NS_ERROR_DOM_QUOTA_REACHED` dipetakan ke `Quota`.
* Executor menyimpan data task dalam satu entri per task.

### Diperbaiki
* Task yang membangunkan dirinya sendiri tidak lagi membuat thread UI macet.
* Hasil `js::eval` yang ditolak (terlalu besar) menggagalkan future-nya, tidak
  menggantung.
* `storage.tsv` yang rusak tidak lagi ditimpa data kosong.

## [Unreleased] — Fase 1: core engine

### Ditambahkan
* Grafik reaktif granular (ADR-011): `computed` / `Computed`, `effect` / `EffectHandle`,
  `batch`, `untrack`, `Signal::with_untracked`, `Signal::get_untracked`,
  `Signal::subscriber_count`.
* Komponen stateful: `component(props, setup) -> ComponentNode` dan
  `Node::Component`. Setup dijalankan sekali per instance; hanya komponen yang sinyalnya
  berubah yang dirender ulang. Props berupa `Signal<P>` (`P: PartialEq + Clone`).
* Lifecycle: `on_mount`, `on_cleanup`, `on_unmount`. Owner scope per runtime/komponen/
  effect dengan urutan dispose yang terdefinisi (LIFO untuk cleanup).
* `Runtime::dispose`, `is_disposed`, `after_apply`, `has_pending_work`,
  `render_count`, `route`.
* `Patch::InsertBefore` dan op wire `"ib"` (ADR-012).
* `task::CancelToken`, `task::CancelGuard`, `Computed::is_disposed` (perbaikan review).
* `examples/patchcount.rs` (hitungan patch deterministik) dan skenario benchmark
  komponen-per-baris serta fan-out 1/100/1.000 subscriber.
* 28 regression test baru di `crates/nusa-core/src/tests_phase1.rs`; E2E web menguji
  daftar komponen ber-key.

### Diubah
* **[breaking]** Render hanya diulang bila sinyal yang **dibaca** oleh render berubah.
  Sebelumnya perubahan sinyal mana pun merender ulang seluruh aplikasi. `mark_dirty()`
  tetap memaksa render ulang semua runtime.
* **[breaking]** `navigate()` yang dipanggil di dalam runtime (handler, render, task,
  interval milik runtime) hanya mengubah route runtime itu. Di luar runtime tetap
  disiarkan ke semua runtime.
* **[breaking]** Task dan interval yang dibuat di dalam runtime/komponen dibatalkan saat
  komponennya di-unmount atau runtime di-dispose/di-drop.
* **[breaking]** Protokol patch v2: `wire::PROTOCOL_VERSION = 2`, `nusa.version = 2`.
  Renderer web menolak interpreter v1.
* **[breaking]** Enum publik `Node` dan `Patch` mendapat variant baru (`Component`,
  `InsertBefore`); `match` exhaustive perlu arm tambahan.
* Keyed diff: awalan dan akhiran yang key-nya sama di posisi sama di-diff di tempat tanpa
  dipindah; hanya bagian tengah yang memakai peta key + LIS. Prepend 1 ke 10.000 baris turun dari 10.007
  menjadi 7 patch, tukar 2 baris dari 9.990 menjadi 2.
* Antrean perintah JS (`js::eval`, `Navigate`) dan sinyal route kini per runtime.
* Model *scope + epoch* P0 diganti grafik reaktif; sinyal "detached" tidak lagi memicu
  render semua runtime.
* Desktop: halaman mengirim event sistem `ready`; `on_mount` pertama menunggunya.
  Penutupan jendela memanggil `Runtime::dispose` sebelum `task::shutdown`.
* Web: `AppHandle::dispose` memanggil `Runtime::dispose` lebih dulu; jadwal bangun hanya
  dibuat bila masih ada pekerjaan tertunda.

### Diperbaiki (review Fase 1)
* **R1 / P0-01:** `computed` kini didaftarkan ke owner dan dihentikan saat komponen atau
  runtime di-dispose (langganan dilepas, tidak menghitung ulang). `Computed::get` setelah
  dispose mengembalikan nilai terakhir; `Computed::is_disposed` ditambahkan (ADR-011).
* **R2 / P0-02:** pembatalan task diteruskan ke thread pekerja native lewat
  `task::CancelToken` / `CancelGuard`. `sleep` bisa diinterupsi; `fetch` berhenti di
  titik periksa berikutnya (best-effort, C15); hasil yang tidak lagi dibutuhkan tidak
  dikirim. `oneshot::Sender::send` membuang nilai bila penerima sudah di-drop (ADR-004).
* Deskripsi optimasi awalan/akhiran keyed diff dikoreksi agar sesuai implementasi
  (ADR-012).

## Fase P0 menuju 1.0

### Ditambahkan
* `Runtime::with_setup`: sinyal yang dibuat di dalam scope runtime terikat ke runtime itu;
  beberapa runtime dalam satu thread tidak lagi saling memicu render (ADR-001).
* `Signal::try_set` / `try_update` dan error `SignalBusy`; pesan panic yang jelas untuk
  pelanggaran aturan pinjam.
* `TaskHandle` (`abort`, `status`, `is_finished`) dan `TaskStatus`; `task::shutdown`.
  Task yang panic ditangkap dan dilaporkan, tidak menjatuhkan aplikasi (ADR-004).
* `interval` mengembalikan `IntervalHandle` (`cancel`); interval 0 ms ditolak.
* `task::oneshot` → `Receiver` menghasilkan `Result<T, Canceled>`.
* Modul `diag` (peringatan/error yang bisa dialihkan; ke `console` di web).
* Modul `policy` dan `ssr::try_render_to_string` (ADR-006).
* Web: `nusa_web::mount(config, setup) -> Result<AppHandle, WebError>` dan
  `AppHandle::dispose()`.
* `wire::PROTOCOL_VERSION` dan pemeriksaan versi interpreter (ADR-010).
* `StorageError` / `StorageErrorKind`.
* `validate_app_id` dan `Config::validate`.
* `nusa_native::check_open_url` dan `OPEN_URL_SCHEMES`.
* Uji E2E: `tests/e2e/web.mjs` (Chromium) dan `tests/e2e/desktop-close.py` (Xvfb).
* CI GitHub Actions, protokol benchmark (docs/benchmark.md), ADR 001–010.

### Diubah
* **[breaking]** `storage::set` dan `storage::remove` mengembalikan
  `Result<(), StorageError>`; trait `storage::Backend` ikut berubah.
* **[breaking]** `task::Receiver` sekarang `Future<Output = Result<T, Canceled>>`.
* **[breaking]** `interval` mengembalikan `IntervalHandle` (sebelumnya `()`); kode yang
  mengabaikan nilai kembalian tidak perlu diubah.
* Key ganda dalam satu daftar tidak lagi merusak DOM: dilaporkan lewat `diag`, lalu daftar
  itu di-diff tanpa key (ADR-003).
* NodeId baru dipakai ulang setelah batch patch selesai; urutan patch dijamin.
* `nusa.apply` di interpreter melewati patch yang gagal dan melaporkannya, alih-alih
  berhenti di tengah batch.
* `nusa_web::launch` tidak lagi panic; kegagalan dilaporkan ke `console.error`.
* `Config::new` selalu menurunkan `app_id` yang valid dari judul.

### Keamanan
* Atribut `on*`, `srcdoc`, tag `script`, dan URL `javascript:`/`vbscript:`/`data:text/html`
  pada atribut URL ditolak di SSR **dan** DOM; interpreter JS menolak lagi sebagai lapis
  kedua.
* `render_page`: `</` di dalam CSS di-escape sehingga tidak bisa menutup `<style>`.
* `open_url` (desktop) hanya menerima `http`, `https`, `mailto`; Windows tidak lagi
  memakai `cmd /C start` (rentan injeksi perintah lewat `&`, `|`, `^`).
* `app_id` divalidasi sebelum dipakai sebagai nama folder data (mencegah path traversal).
* `nusa serve`: percent-decode lalu tolak `..`, file tersembunyi, backslash, NUL, dan
  symlink yang keluar dari folder; hanya GET/HEAD; satu thread per koneksi dengan batas
  waktu.
* `nusa new` memvalidasi nama paket; `NUSA_PATH` di-escape sebagai string TOML.

### Diperbaiki
* Penyimpanan file desktop: error tulis kini dilaporkan dan nilai di memori tidak berubah
  bila penulisan gagal.
* `nusa dev` menghentikan aplikasi yang dijalankannya saat menerima Ctrl+C/SIGTERM/SIGHUP.
* Penutupan jendela desktop membatalkan semua task dan timer sebelum keluar.

## [0.1.0]
* Rilis awal: Signal, VDOM + patch, `view!`, `memo`, router, async/HTTP, storage, API
  perangkat, SSR, CLI (`new`, `run`, `build web`, `serve`, `dev`).
