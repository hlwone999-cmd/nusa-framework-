# ADR-013: Keandalan executor, timer, HTTP, dan storage

Status: **Accepted** (diimplementasikan di Fase 2, 2026-12-06). Melanjutkan ADR-004
(pembatalan task) dan ADR-009 (storage).

## Konteks

Temuan pra-Fase 2 ([audit/baseline.md](../audit/baseline.md#pra-fase-2--2026-12-06-commit-2317375)):

* `task::run_ready` berputar sampai antrean kosong. Task yang membangunkan dirinya
  sendiri di setiap poll membuat thread UI tidak pernah kembali ke event loop
  (*starvation*), dan tidak ada cara melihat task yang menggantung.
* Desktop memakai satu thread tidur per interval (P7), dan tick menumpuk bila UI lambat.
* HTTP tidak punya timeout per permintaan maupun batas ukuran yang bisa diatur. Error
  berupa `String`, sehingga timeout, pembatalan, dan gangguan jaringan tidak bisa
  dibedakan. Web tidak membatalkan `fetch` (C16).
* Storage desktop: bila `storage.tsv` gagal dibaca (UTF-8 rusak, izin), data dianggap
  kosong dan `set()` berikutnya **menimpa file asli**. Baris rusak dibuang diam-diam,
  dan tidak ada `fsync`.

Ketentuan: tanpa rewrite, API stabil dipertahankan sejauh mungkin, dan Web serta Linux
tetap berjalan.

## Keputusan

### 1. Executor adil dengan diagnostik (`task.rs`, `clock.rs`)

* `run_ready` mem-poll paling banyak `POLL_BUDGET = 256` task per panggilan, urut FIFO.
  Task yang bangun lagi masuk ke belakang antrean. Bila masih ada yang siap, notifier
  renderer dipanggil sehingga sisa task berjalan di giliran event loop berikutnya,
  setelah input dan render sempat diproses.
* `task::yield_now()` menyerahkan giliran dari dalam loop panjang.
* Setiap poll diukur dengan jam monoton `clock::now_ms()`. Native memakai `Instant`;
  web memasang `performance.now()` lewat `clock::set_clock` karena `Instant` tidak
  ada di wasm32. (Revisi pra-Fase 4: semula `Date.now`, yang mengikuti jam dinding
  dan bisa melompat/mundur. `now_ms` kini juga dijamin tidak pernah mundur per
  thread dan mengabaikan nilai non-hingga.) Poll di atas `SLOW_POLL_MS = 50` dilaporkan **sekali per task** lewat
  `diag::warn`.
* `task::snapshot() -> Vec<TaskInfo>` (id, jumlah poll, umur, punya owner) untuk
  menemukan task yang menggantung. `TaskHandle::id()` menghubungkan handle dengan
  entri snapshot.
* Data task (future, status, owner, meta) disimpan dalam **satu** entri per task:
  satu pencarian hash per poll. Antrean siap memakai `VecDeque`, dan jam dibaca sekali
  per poll (waktu selesai satu poll = waktu mulai poll berikutnya).

### 2. Timer desktop satu thread (`nusa-native/src/timers.rs`)

* Satu thread `nusa-timer` melayani semua interval: min-heap deadline dan `Condvar`.
  Thread berhenti dan di-*join* saat jendela ditutup.
* *Coalescing*: selama tick sebelumnya belum diproses thread UI, tick baru untuk timer
  itu dilewati (seperti `setInterval` di browser). Jadwal yang tertinggal tidak dikejar.
* Timer yang dibatalkan tidak pernah dipicu lagi dan dibuang dari jadwal.

### 3. HTTP (`nusa_core::http`, renderer web dan native)

* `Request` mendapat `timeout` (bawaan `DEFAULT_TIMEOUT` = 30 dtk) dan
  `max_response_bytes` (bawaan `DEFAULT_MAX_RESPONSE_BYTES` = 10 MiB), dengan builder
  `.timeout()` / `.max_response_bytes()`.
* `Request::validate()` dijalankan kedua renderer sebelum mengirim:
  * metode berupa token HTTP;
  * URL yang punya skema harus `http`/`https`; URL relatif boleh di web, tetapi
    ditolak di native;
  * tanpa spasi atau karakter kontrol;
  * nama header berupa token, nilai header tanpa CR/LF/NUL;
  * timeout lebih dari 0.
* Kegagalan berupa `http::Error { kind, message }` dengan `ErrorKind`:
  `InvalidRequest`, `Timeout`, `Canceled`, `TooLarge`, `Network`, `Decode`,
  `Unsupported`. `From<Error> for String` dipertahankan untuk migrasi.
* **Web:** `AbortController` dan `setTimeout`. Guard membatalkan permintaan dan timer
  saat future di-drop (task di-abort atau komponen di-unmount), sehingga browser
  benar-benar memutus koneksi (C16 selesai). Bila tersedia, `content-length` diperiksa
  sebelum body dibaca.
* **Native:** `timeout_global` ureq per permintaan (mencakup koneksi sampai body
  selesai). `content-length` diperiksa lebih dulu, lalu body dibaca dengan batas
  `limit + 1` sambil memeriksa token pembatalan. Body yang bukan UTF-8 menjadi `Decode`.
* Status 4xx/5xx tetap `Ok(Response)`.

### 4. Storage desktop (`FileStorage`)

* File tidak ada (atau induknya bukan folder): storage kosong dan bisa ditulis.
* File ada tetapi **tidak bisa dibaca** (izin, berupa direktori, I/O): storage menjadi
  **hanya-baca**. `set`/`remove` gagal dengan `StorageErrorKind::Unavailable`, dan
  `diag::error` dilaporkan. Data asli tidak pernah ditimpa.
* File **rusak** (bukan UTF-8 atau ada baris tanpa tab): file asli disalin ke
  `storage.tsv.corrupt-<ms>` sebelum ada penulisan, dan baris yang valid tetap dipakai
  (UTF-8 dibaca *lossy*). Bila penyalinan gagal, storage menjadi hanya-baca.
* Penulisan: file sementara → `write_all` → `fsync` → `rename` → `fsync` direktori
  (unix, best-effort). Setelah listrik padam, isinya lama atau baru, bukan file kosong.
* Web: `QuotaExceededError` dan `NS_ERROR_DOM_QUOTA_REACHED` dipetakan ke `Quota`.

## Alternatif yang ditolak

* **Anggaran waktu (ms) alih-alih jumlah poll:** perlu membaca jam sebelum setiap poll
  untuk memutuskan berhenti, dan hasilnya tidak deterministik di tes. Jumlah poll
  ditambah diagnostik poll lambat sudah menutup kasus nyata.
* **Timer native lewat `tao` `ControlFlow::WaitUntil`:** mengikat penjadwalan ke event
  loop renderer dan menyulitkan uji unit; thread khusus lebih mudah diuji dan dimatikan.
* **Mengembalikan `Err(String)` dan menambah API baru untuk error terstruktur:** dua
  jalur API untuk hal yang sama. Dipilih *breaking change* kecil dengan
  `From<Error> for String`.
* **Mengosongkan storage yang tidak bisa dibaca (perilaku lama):** kehilangan data
  diam-diam lebih buruk daripada error yang terlihat.

## Konsekuensi

* `run_ready` bisa kembali sebelum antrean kosong. Renderer bawaan sudah menangani ini
  lewat notifier; renderer pihak ketiga yang memanggil `run_ready` sekali harus
  memasang notifier atau memanggilnya lagi (lihat migrasi).
* Overhead pencatatan per poll: micro-benchmark 10.000 task × 11 poll naik dari
  35–37 ms menjadi 42–44 ms (min, release, mesin yang sama; lihat
  [benchmark.md](../benchmark.md)).
* Web tanpa `content-length` (chunked) tetap membaca seluruh body ke memori sebelum
  batas diperiksa; lihat known issue C17.
* Native: fase koneksi/TLS/header tetap tidak bisa diinterupsi dari token pembatalan
  (C15), tetapi kini dibatasi timeout per permintaan.

## Pengujian

* `crates/nusa-core/src/tests_phase2.rs`:
  * executor: starvation, round-robin, poll lambat dilaporkan sekali, `snapshot`, jam;
  * HTTP: validasi, nilai bawaan, konversi error.
* `crates/nusa-native/src/timers.rs`: banyak timer pada satu thread, pembatalan,
  coalescing, shutdown.
* `crates/nusa-native/src/lib.rs`:
  * HTTP: sukses, timeout, batas body dengan dan tanpa `content-length`, body
    non-UTF-8, permintaan tidak valid, build tanpa fitur `http`;
  * storage: UTF-8 rusak, baris rusak, file tidak terbaca → hanya-baca, file sehat
    tanpa cadangan.
* E2E web (`tests/e2e/web.mjs`): sukses, timeout 150 ms, `TooLarge` dengan dan tanpa
  `content-length`, URL `file:` ditolak, permintaan menggantung di-abort saat komponen
  di-unmount (server melihat koneksi ditutup), kuota `localStorage`.
* E2E desktop (`tests/e2e/desktop-close.py`): 21 interval dilayani tepat satu thread
  `nusa-timer`, dan proses keluar bersih.
