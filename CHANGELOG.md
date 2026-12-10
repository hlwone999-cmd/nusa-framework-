# Changelog

Format mengikuti [Keep a Changelog](https://keepachangelog.com/id-ID/1.1.0/).
Perubahan yang merusak kompatibilitas ditandai **[breaking]** dan dijelaskan di
[docs/migration.md](docs/migration.md).

## [Unreleased] — Fase 5A: distribusi dan nama Transcendence

### Keamanan (remediasi audit eksternal 2026-12-10 — AUD-01..AUD-15)

Cabang `audit/remediasi-2026-12` menutup temuan laporan audit independen
atas basis komit `a192aae`; status lengkap per temuan ada di
[docs/known-issues.md](docs/known-issues.md).

* **CI hardening (AUD-03):** `permissions: contents: read` di tingkat atas
  ketiga workflow dan seluruh action dipatok commit SHA penuh (bukan
  tag/branch) — ci.yml, supply-chain.yml, release.yml.
* **Tata kelola (AUD-12):** SECURITY.md (jalur laporan kerentanan privat) dan
  CONTRIBUTING.md.
* **Dev server (AUD-02 / SF-10):** header Host wajib loopback
  `localhost`/`127.0.0.1(:port)`; host lain ditolak **421** sehingga DNS
  rebinding tidak bisa mengambil isi folder dist. Jumlah koneksi aktif
  dibatasi 64; kelebihan ditolak **503** tanpa membuat thread baru.
* **CSP (AUD-01 / SF-07, dikurangi):** skrip muat-ulang dev server tidak lagi
  inline — disajikan sebagai berkas eksternal same-origin `/__nusa/reload.js`.
  `'unsafe-inline'`/`'unsafe-eval'` untuk bootstrap inline dan `js::eval`
  tetap kompatibilitas sementara (refactor nonce/hash dijadwalkan
  pasca-rilis); frasa CSP yang jujur kini wajib di teks crates.io/README
  (lihat `docs/csp.md` dan runbook publish).
* **docs.rs (AUD-04):** blok `[package.metadata.docs.rs]` pada `transcendence`
  dan `transcendence-native` (target `wasm32-unknown-unknown`; native tanpa
  fitur `http`) sehingga build dokumentasi tidak lagi menarik tao/wry/GTK.
* **Publish hari-H (AUD-05, AUD-14):** runbook baru
  [docs/publish-runbook.md](docs/publish-runbook.md) — pemeriksaan ulang
  ketersediaan nama, urutan publish enam crate lockstep `=0.1.0`, tag +
  GitHub Release manual, konsekuensi yank.
* **Native (AUD-10):** `open_url` menolak karakter kontrol ter-encode persen
  (`%0d`/`%0a`) — celah injeksi header pada klien mail via `mailto:` ditutup.
* **Native (AUD-11):** `data_dir` men-sanitasi `app_id` — segmen `..`/`.` dan
  karakter ilegal tidak bisa mengeluarkan jalur dari folder data.
* **Dokumentasi (AUD-08, AUD-09):** docstring `wire.rs` disinkronkan ke 0.1;
  batasan lapis JS (ResourcePolicy) didokumentasikan di ADR-024.
* **Kebijakan bahasa (AUD-13):** ADR-025 — README/description crate bahasa
  Inggris + `README.id.md`, pesan runtime Indonesia untuk 0.1.0, migrasi
  pesan error ke bahasa Inggris di 0.2.0.
* **Masih terbuka (bukan perubahan kode):** AUD-06/AUD-07 verifikasi runtime
  Windows/macOS (butuh mesin uji), AUD-15 penataan repo GitHub (nama,
  description, topics) — dijalankan lewat pengaturan GitHub.

### Keamanan (remediasi Phase 2 — SF-06)

* **[breaking]** Resource eksternal kini **ditolak secara default** di HTML dan CSS.
  Resource relatif/same-origin dan `data:` gambar raster tetap diizinkan. Origin
  eksternal harus didaftarkan eksplisit per jenis resource (`Style`, `Image`,
  `Font`, `Frame`, `Media`, `Connect`) melalui
  `Config::allow_origin`/`ResourcePolicy::allow_origin`; wildcard ditolak.
* **[breaking]** `style`, `<style>`, `TrustedCss`, dan `Config.css` divalidasi dengan
  tokenizer CSS (`cssparser`). `@import`, `url()`, `image-set()`,
  `-webkit-image-set()`, `@font-face`, escape CSS, dan komentar diperiksa.
  `data:image/svg+xml`, `data:text/css`, dan data non-gambar ditolak.
* **[breaking]** `<img src/srcset>`, `<source>`, `<video>`, `<audio>`, `<track>`,
  `<iframe>`, `<frame>`, `<embed>`, `<object>`, `<link>`, `<use>`, `<image>`,
  `<feImage>`, `<body/table background>`, `<a ping>`, dan style attribute mengikuti
  kebijakan resource. `href` pada `<a>`/`<area>` tetap navigasi.
* CSP default-deny dipasang pada halaman native dan web; dev server mengirim
  header CSP untuk HTML. SSR menyediakan `ResourcePolicy::csp_header()` dan
  dokumentasi host di `docs/csp.md`. `'unsafe-inline'`/`'unsafe-eval'` tetap
  diizinkan sementara sampai SF-07/D15-c.
* Tes: `tests_phase2_css.rs` (escape/komentar/@import/url()/image-set/@font-face/
  allowlist/CSP) dan `tests/e2e/phase2-resources.mjs` (Chromium: request eksternal
  diblokir, same-origin/data raster diizinkan).
* Verifikasi: Linux/Chromium. WebView2/WKWebView/WebKitGTK selain Linux
  **UNVERIFIED** sampai diuji. ADR-024.

### Keamanan (remediasi Phase 1)
* **[breaking]** Kebijakan HTML menolak lebih banyak konstruksi yang dapat mengeksekusi skrip
  atau mengalihkan data ke host lain, berlaku **identik di SSR dan DOM** (fase remediasi Phase 1):
  - tag animasi SVG (`animate`, `set`, `animateTransform`, `animateMotion`, `discard`) — SF-01/KB-04;
  - tag `<base>` — SF-03;
  - atribut `http-equiv` (mis. `<meta http-equiv=refresh>`) — SF-04;
  - `data:` non-gambar (SVG/XHTML/XML) pada atribut URL; `data:image/png|jpeg|gif|webp|avif|bmp|ico|apng`
    tetap diizinkan — SF-02;
  - `action`/`formaction` hanya menerima URL **relatif/tanpa skema**; URL absolut atau
    protocol-relative (`//host`) ditolak (perubahan kompatibilitas) — SF-05.
* Jalur DOM membuat elemen di dalam `<svg>` dengan namespace SVG yang benar (`createElementNS`);
  anak `<foreignObject>` tetap HTML. Sebelumnya elemen SVG dibuat di namespace XHTML (SF-12/KB-04).
  Protokol patch tidak berubah.
* Tes baru: `crates/transcendence-core/src/tests_phase5_p0.rs` (policy/SSR/DOM/paritas) dan
  `tests/e2e/phase1-security.mjs` (Chromium; dijalankan di job CI "Web").

### Ditambahkan
* `transcendence licenses` (TD-37 Tahap 0–4, ADR-023): notice lisensi pihak ketiga per paket dan
  target (`x86_64-unknown-linux-gnu`, `x86_64-pc-windows-msvc`, `wasm32-unknown-unknown`), memakai
  cargo-about 0.9.3 yang dipatok (dipasang otomatis bila belum ada; `--no-install`). Gagal bila
  lisensi tidak dikenal, checksum salah, placeholder, atau notice tidak lengkap. Target Apple
  ditolak (TD-37 K1). Perintah ini opsional; `transcendence build` tidak berubah.
* Arsip CLI Linux/Windows memuat `THIRD-PARTY-LICENSES.md`; verifikasi rilis menolak notice yang
  hilang/usang dan artefak macOS. `transcendence doctor` memeriksa cargo-about (peringatan saja).
* Job CI "Third-party notices (TD-37)".

### Diubah
* Workflow "Release artifacts" tidak lagi membuat arsip CLI macOS (TD-37 K1); macOS dibangun dan
  diuji sebagai job internal. Toolchain rilis dipatok ke **1.100.1** (sebelumnya 1.97.0), termasuk
  job paket `.crate` yang sebelumnya memakai `stable` mengambang. `scripts/check-std-notice.sh`
  menggagalkan rilis bila toolchain atau `COPYRIGHT-library.html`-nya berbeda dari yang
  diverifikasi (`RELEASE_STD_NOTICE_SHA256`). Notice pustaka standar Rust 1.100.1 jauh lebih
  besar (141 crate hulu, sebelumnya 25). MSRV tetap 1.92.

### Diubah
* **[breaking]** Nama produk menjadi **Transcendence Framework**. Package diganti nama
  (ADR-018, [docs/distribution.md](docs/distribution.md)): `nusa` → `transcendence`,
  `nusa-core` → `transcendence-core`, `nusa-macros` → `transcendence-macros`,
  `nusa-web` → `transcendence-web`, `nusa-native` → `transcendence-native`,
  `nusa-cli` → `transcendence-cli`. Folder `crates/` mengikuti. Lihat
  [docs/migration.md](docs/migration.md#fase-4--fase-5a).
* Dependensi internal memakai `version = "=0.1.0"` di samping `path`, sehingga
  `cargo publish --workspace --dry-run` lulus.
* Metadata package: `repository`, `description`, `readme`, `keywords`, `categories`; README
  per crate.
* Dokumentasi crate dan README tidak lagi mengklaim dukungan Android/iOS/Windows/macOS
  setara rilis; mengikuti D2 (ADR-019).

* **[breaking]** Executable CLI bernama `transcendence` (D9, ADR-021); `nusa` tidak lagi dipasang,
  juga tidak sebagai alias. Flag `--nusa-path` menjadi `--transcendence-path`. `window.nusa`,
  `nusa.js`, `NUSA_*`, dan `[nusa:*]` tetap sebagai *legacy compatibility identifiers*.

### Diperbaiki
* Template `transcendence new` tidak lagi jatuh ke `nusa = "0.1"` (crate milik proyek lain di
  crates.io). Tanpa repo lokal, template memakai `transcendence = "<versi CLI>"` dan CLI
  menjelaskan kegagalan bila crate belum dipublikasikan.
* Checkout lama (`crates/nusa`) yang diberikan lewat `--transcendence-path`/`NUSA_PATH` ditolak
  dengan saran, bukan menghasilkan dependensi yang rusak.
* Nama proyek yang sama dengan package framework (`transcendence`, ...) ditolak.
* CLI tidak lagi panic ("failed printing to stdout: Broken pipe", kode 101) saat stdout atau
  stderr ditutup pembacanya, mis. `transcendence info | head -1` (KB-14, T11). Hanya
  `BrokenPipe` yang diabaikan: output yang tidak terbaca dibuang dan perintah keluar dengan
  kodenya sendiri. Error tulis lain (mis. disk penuh) tidak ditelan: dilaporkan sekali sebagai
  `error: gagal menulis ke stdout: ...` dan kode keluar 0 menjadi 1 (kode error perintah
  sendiri tetap). `transcendence dev` tetap berjalan dan tetap menghentikan aplikasi anaknya.
  Tes regresi `crates/transcendence-cli/tests/broken_pipe.rs` (pipe tertutup; `/dev/full`
  di Linux) dan unit test `out::tests`.
* Keamanan dependensi: `serde_json` dinaikkan **1.0.154 → 1.0.157** di `Cargo.lock` (hanya versi
  dan checksum; `Cargo.toml`, `deny.toml`, dan dependensi lain tidak berubah). Menutup
  **RUSTSEC-2026-0649** (*RawValue* dari `Map` melewati validasi JSON), **RUSTSEC-2026-0650**
  (stack overflow saat mem-parse `Value` dari input tak tepercaya), dan **RUSTSEC-2026-0659**
  (pesan galat non-UTF-8 untuk key map `bool`; tertambal sejak 1.0.156; ID ditetapkan
  2026-12-08, sebelumnya placeholder `RUSTSEC-0000-0000`). Tidak ada
  perubahan API atau MSRV (`rust-version` serde_json = 1.71; fitur yang dipakai tetap
  `default`/`std`, tanpa `raw_value`). Lihat [docs/supply-chain.md](docs/supply-chain.md).

### Ditambahkan
* `scripts/check-distribution.sh` dan job CI "Distribusi": publish dry-run dan build
  proyek hasil `transcendence new` (mode crates.io) terhadap crate hasil `cargo package`.
* ADR-018 (distribusi dan nama), ADR-019 (keputusan D2–D4 sebagai arah).
* ADR-022: keenam crate `transcendence*` dipublikasikan (D11, disetujui pemilik) dan hasil uji
  MSRV (workspace lulus di rustc 1.92.0, ditolak di 1.91.0 oleh gtk-rs).
* **MSRV Rust 1.92** (disetujui pemilik): `rust-version = "1.92"` di `[workspace.package]`,
  diwarisi keenam crate publik. Job CI "MSRV 1.92.0" menjalankan tes workspace dan cek wasm32
  dengan toolchain 1.92.0 di Linux, Windows, dan macOS.
* Pemeriksaan rantai pasok: `deny.toml` dan workflow CI "Supply chain" (`cargo deny check` +
  `cargo audit`, juga terjadwal mingguan). Hasil pertama: 0 kerentanan. Lihat
  [docs/supply-chain.md](docs/supply-chain.md).
* Lisensi dependensi `MPL-2.0`, `CDLA-Permissive-2.0`, dan `BSL-1.0` disetujui pemilik; kewajiban
  masing-masing didokumentasikan di docs/supply-chain.md. `deny.toml` kini juga menolak lisensi
  di daftar izin yang tidak dipakai (`unused-allowed-license = "deny"`).
* Workflow "Release artifacts" (`release.yml`) dan `scripts/package-cli.sh`: verifikasi
  distribusi, paket `.crate` + `SHA256SUMS`, dan arsip executable `transcendence` untuk
  Linux, Windows, macOS sebagai artefak workflow. **Tidak** mempublikasikan ke crates.io dan
  tidak membuat GitHub Release. `scripts/verify-release-artifacts.sh` (job "Verifikasi artefak +
  checksum") mengunduh ulang semua artefak dan memeriksa checksum, tepat enam `.crate`, dan isi
  arsip CLI; langkah penjaga menggagalkan workflow bila ada `cargo publish` tanpa `--dry-run`
  atau langkah pembuat GitHub Release. Lihat [docs/release.md](docs/release.md).

* Lisensi `MIT OR Apache-2.0` disetujui pemilik (ADR-020): `LICENSE-MIT` dan `LICENSE-APACHE`
  dengan notice `Copyright (c) 2026 Femas Syahrul Khusnaini`, di akar repo dan di setiap crate
  publik.

### Belum
* Tidak ada publish ke crates.io.

## [Unreleased] — Fase 4: DX & tooling

### Ditambahkan
* CLI (ADR-017, [docs/cli.md](docs/cli.md)):
  * perintah `nusa doctor` (toolchain host/web wajib; Android/iOS peringatan), `nusa info`,
    `nusa test [-- arg]`, `nusa clean [--all]`, `nusa build desktop`, `nusa --version`,
    serta `--help` untuk setiap perintah;
  * `nusa dev --poll`: notifikasi filesystem (`notify`) dengan fallback polling dan debounce 200 ms;
  * `nusa build web` memeriksa target wasm32 dan kecocokan versi `wasm-bindgen` CLI dengan
    `Cargo.lock` sebelum build, lalu mencetak perintah perbaikan yang tepat;
  * `build`/`dev` untuk `android`/`ios` gagal dengan penjelasan prasyarat (masih experimental);
  * error menyertakan `saran:`; salah ketik perintah diberi usulan;
  * MIME `serve`: font (woff/woff2/ttf/otf), webp, avif, gif, txt, map, webmanifest, xml,
    audio/video umum, dan pdf.
* Template `nusa new` ([docs/cli.md](docs/cli.md#transcendence-new-nama---transcendence-path-dir)):
  * `view!`, fungsi `app()` yang dipakai bersama oleh `main` dan tes `TestApp`, README,
    dan `[workspace]` kosong;
  * `--nusa-path`, lalu repo tempat CLI dibangun dipakai sebelum crates.io.
* `TestApp` ([docs/testing.md](docs/testing.md)):
  * selektor gabungan (`button.utama[type=submit]`), keturunan (`ul li`), dan anak (`ul > li`);
  * `count`, `texts`;
  * `assert_text`, `assert_attr`, `assert_exists`, `assert_missing`, `assert_count` dengan
    pesan berisi nilai dan HTML;
  * jam palsu untuk `interval`: `advance(ms)`, `now()`, `active_intervals()`.
* `view!`: diagnostik yang menunjuk token yang salah untuk tag tidak ditutup (menunjuk
  tag pembuka), tag penutup tanpa pembuka, fragment `<>`, atribut ganda, teks tanpa kutip,
  handler event berupa string, handler hilang, dan nama `on:`/`class:` kosong.
  Grammar ada di [docs/view-macro.md](docs/view-macro.md).
* Tes:
  * 39 tes baru (165 → 204):
    * CLI 21 (5 → 26);
    * `testing`/`tests_phase4` 11;
    * macro 5 unit (span);
    * `trybuild` 1 (12 kasus compile-fail);
    * 1 doc-test.
  * E2E web 4 → 6: proyek `nusa new` disajikan oleh `nusa serve` sungguhan (MIME,
    `nosniff`, klik) dan `nusa dev web` membuild ulang serta memuat ulang halaman saat
    `src/main.rs` diubah.
  * CI menjalankan `nusa doctor` dan template `new → test` (Linux) serta
    `new → build web` (web).

### Diubah
* **[breaking]** CLI: perintah tak dikenal, perintah tak lengkap, flag tak dikenal, flag
  tanpa nilai, nilai tidak valid, dan argumen berlebih kini keluar dengan **kode 2**.
  Sebelumnya ada yang mencetak bantuan dengan kode 0 dan ada yang diabaikan diam-diam.
  `nusa` tanpa perintah juga kode 2.
* **[breaking]** `TestApp`:
  * selektor yang tidak valid membuat tes panic; sebelumnya diam-diam tidak cocok;
  * `interval` di dalam `TestApp` kini dijadwalkan ke jam palsu, bukan antrean
    `timer::take_pending` (Internal).
* CLI membaca `Cargo.toml`/`Cargo.lock` dengan crate `toml` dan `cargo metadata` dengan
  `serde_json`. `name = 'kutip'` kini diterima, dan root workspace memberi error yang
  menyebut anggotanya.

### Diperbaiki
* `nusa build`/`run`/`dev` tidak lagi salah membaca kunci seperti `namespace-x` sebagai
  nama paket.
* Path Windows yang di-escape di `cargo metadata` diurai dengan benar.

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
