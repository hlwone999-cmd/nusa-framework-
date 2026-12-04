# Changelog

Format mengikuti [Keep a Changelog](https://keepachangelog.com/id-ID/1.1.0/).
Perubahan yang merusak kompatibilitas ditandai **[breaking]** dan dijelaskan di
[docs/migration.md](docs/migration.md).

## [Unreleased] — fase P0 menuju 1.0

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
