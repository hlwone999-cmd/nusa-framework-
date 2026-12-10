# Masalah yang diketahui

Angka benchmark di sini diambil dari [docs/audit/baseline.md](audit/baseline.md) (bagian
"Pra-Fase 1" dan "Fase 1", median dalam ms). Mesinnya VM bersama dengan noise hingga ±25%,
jadi angka ditulis sebagai rentang.

Status: **Terbuka** · **Fase 1** = dijadwalkan di Fase 1 · **Selesai** = diperbaiki
(baris dipertahankan sebagai riwayat, dengan referensi perbaikannya).

## Temuan review Fase 1 (commit d1861fd)

| # | Temuan | Perbaikan | Status |
|---|---|---|---|
| R1 (P0-01) | `computed()` memakai `current_owner()` tetapi tidak mendaftar ke owner; computed tetap menghitung ulang dan berlangganan setelah komponen/runtime di-dispose bila handle-nya masih disimpan. | Owner menyimpan `Weak` ke computed dan menghentikannya saat dispose: langganan ke sumber dan pengamat dilepas, fungsi tidak dijalankan lagi. `Computed::get()` setelah dispose mengembalikan nilai terakhir (beku); bila belum pernah dihitung, dihitung sekali tanpa pelacakan. `Computed::is_disposed()` ditambahkan. ADR-011 §2. | **Selesai** (diterima, di `main` sejak 2317375) |
| R2 (P0-02) | `TaskHandle::abort()` membuang future, tetapi thread pekerja `sleep()`/`fetch()` native tetap berjalan dan bisa mengirim hasil. | `task::CancelToken` + `CancelGuard` (dibatalkan saat future di-drop). `sleep` menunggu di `Condvar` dan berhenti seketika; `fetch` memeriksa token sebelum koneksi dan di antara potongan body; pekerja tidak pernah mengirim hasil yang tidak dibutuhkan; `oneshot::Sender::send` membuang nilai bila penerima sudah hilang. ADR-004. Batasan best-effort: C15. | **Selesai** (diterima, di `main` sejak 2317375) |

## Core engine

| # | Masalah | Dampak / bukti | Status |
|---|---|---|---|
| C1 | Tidak ada patch `InsertBefore`; keyed diff hanya bisa memindah ke akhir (`Append`). | Pra-Fase 1: prepend 1 ke 10.000 = 10.007 patch, tukar 2 = 9.990 patch | **Selesai** (Fase 1, ADR-012): 7 dan 2 patch |
| C2 | Render selalu dari fungsi render akar; tidak ada dependency tracking per komponen. | Pra-Fase 1: ubah 1 dari 10.000 tanpa memo 17,0–22,8 ms | **Selesai** (ADR-011): dengan komponen per baris ≈ 0,001–0,002 ms. Render akar tanpa komponen tetap O(n) |
| C3 | Belum ada `computed`, `effect`, `batch`. | | **Selesai** (ADR-011) |
| C4 | Belum ada lifecycle komponen dan owner scope per komponen. | | **Selesai** (ADR-011): `on_mount`/`on_cleanup`/`on_unmount` |
| C5 | Sinyal "detached" menaikkan epoch global; semua runtime merender ulang. | | **Selesai** (ADR-011): hanya observer yang membaca sinyal itu |
| C6 | Sinyal route global per thread; `navigate()` memengaruhi semua runtime. | | **Selesai** (ADR-011): route per runtime; `navigate()` di luar runtime masih disiarkan (disengaja) |
| C7 | Antrean perintah (`Navigate`, `Eval`) global per thread. | | **Selesai** (ADR-011): outbox per runtime |
| C8 | Task dan interval tidak terikat ke runtime/komponen; unmount tidak membatalkan apa pun. | | **Selesai** (ADR-011, ADR-004): dibatalkan saat owner di-dispose |
| C9 | Berhenti berlangganan mencari di vektor subscriber: O(jumlah subscriber sumber). | Unmount massal komponen yang membaca **satu** sinyal yang sama: O(n²). Fan-out 1.000 subscriber: 0,4–0,6 ms per perubahan | Terbuka |
| C10 | `effect` yang dibuat di luar owner mana pun (sebelum `Runtime::new`) hidup sampai `EffectHandle::dispose()`. | Kebocoran bila dibuat berulang di luar runtime | Terbuka (disengaja, kompatibel 0.1) |
| C11 | Satu `ComponentNode` hanya bisa dipasang sekali (setup `FnOnce`). | Dipasang kedua kalinya: dilaporkan `diag::error`, tidak dirender | Terbuka (disengaja) |
| C12 | `view!` belum punya sintaks tag untuk komponen stateful; komponen disisipkan sebagai ekspresi `{component(..)}`. | Ergonomi | Terbuka |
| C13 | Fungsi render akar tanpa komponen tetap merender seluruh pohon saat sinyal yang dibacanya berubah. | ubah 1 dari 10.000 tanpa memo/komponen: masih 20–27 ms | Terbuka (pakai komponen per baris atau `memo`) |
| C14 | Benchmark Rust hanya mengukur render + diff; waktu penerapan patch di DOM/webview belum diukur otomatis. | Manfaat `InsertBefore` di browser belum dikuantifikasi dalam ms | Terbuka |
| C15 | `fetch` native: fase koneksi, pengiriman request, dan menunggu header di `ureq` tidak bisa diinterupsi dari token pembatalan. | Setelah task dibatalkan, pekerja bisa hidup sampai header tiba atau `Request::timeout` (bawaan 30 dtk) habis; hasilnya dibuang. Diuji: `late_http_result_is_discarded_after_unmount`, `http_timeout_is_enforced_per_request` | Terbuka (best-effort; Fase 2: kini dibatasi timeout per permintaan, ADR-013) |
| C16 | `fetch` web tidak memakai `AbortController`: membatalkan task membuang future, tetapi browser tetap menyelesaikan request. | Hasil diabaikan; bandwidth tetap terpakai | **Selesai** (Fase 2, ADR-013): abort saat future di-drop; E2E: server melihat koneksi ditutup saat komponen di-unmount |
| C17 | `fetch` web tanpa `content-length` (chunked) membaca seluruh body lewat `arrayBuffer()` sebelum batas ukuran diperiksa. | Respons besar tanpa `content-length` tetap memakan memori browser sebelum ditolak `TooLarge`. Native membaca bertahap dan berhenti di batas | Terbuka (perlu pembacaan `ReadableStream`) |
| C18 | Anggaran executor berupa jumlah poll (256), bukan waktu; satu poll yang lambat tetap memblokir UI. | Poll > 50 ms dilaporkan sekali per task; tidak dipotong | Terbuka (disengaja; pakai `yield_now` atau thread pekerja) |
| C19 | Diagnostik executor menambah ≈0,07 µs per poll. | Micro-benchmark 10.000 task × 11 poll: 35–37 → 42–44 ms (min) | Terbuka (diterima) |
| C20 | Kontrak renderer tidak atomik: patch gagal dilewati dan sisanya diterapkan. | DOM bisa berbeda dari VDOM setelah error; dilaporkan `diag::error` (ADR-005) | Terbuka (disengaja) |
| C21 | `TestRenderer` meniru `nusa.js` tetapi bukan DOM sungguhan: tidak ada CSS, layout, fokus, atau default action browser (submit, klik tautan). Selektor: gabungan, keturunan, dan anak (Fase 4); tanpa pseudo-class/daftar. | Perilaku khas browser tetap perlu E2E | Terbuka (disengaja) |
| C23 | Web memakai `Date.now()` (jam dinding) untuk diagnostik task; mengubah jam sistem membuat durasi poll palsu (mis. 60.000 ms) atau umur task negatif. | Temuan review Fase 3 | **Selesai** (pra-Fase 4): `performance.now()` + penjaga monoton di `clock::now_ms`; E2E dengan `Date.now` melompat |
| C22 | Ukuran wasm showcase naik 8,0% di Fase 3 (318.198 → 343.606 B; gzip +8.067 B). | Router, capability, dan kontrak renderer ikut terkompilasi walau tidak dipakai | Terbuka |

## Platform

| # | Masalah | Dampak / bukti | Status |
|---|---|---|---|
| P1 | WebKitGTK macet pada `history.pushState` di halaman `load_html`; route desktop tidak disimpan di URL. | Ditangani dengan `urlSync=false`; sejak Fase 3 riwayat back/forward disimpan di stack `nusa.js` (maks. 200 entri, hilang saat aplikasi ditutup) | Terbuka (workaround; riwayat **Selesai**, ADR-015) |
| P2 | Android/iOS belum dibuktikan (build → install → runtime). Build Android dengan fitur `http` butuh clang NDK untuk `ring`. | Mobile berstatus experimental | Terbuka (butuh mesin NDK/Xcode) |
| P3 | `open_url` belum didukung di mobile; tombol back fisik Android belum ke router. | `router::back()` sudah ada (Fase 3); tinggal menghubungkan tombol fisik | Terbuka |
| P4 | Windows dan macOS: lulus build/tes di CI, tetapi aplikasi belum dijalankan dengan jendela sungguhan. | | Terbuka |
| P5 | Notifikasi, geolokasi, getar belum diuji otomatis; clipboard desktop hanya diverifikasi "melaporkan sukses". | Fase 3: capability, izin, geolokasi, getar, dan `Unsupported` diuji di Chromium (ADR-008). Notifikasi dan clipboard read belum diuji di browser; WebKitGTK/WebView2/WKWebView belum diuji sama sekali | Terbuka (sebagian) |
| P6 | Web: hanya satu aplikasi per halaman (`WebError::AlreadyMounted`), karena interpreter memakai `window.nusa`. | | Terbuka |
| P7 | Desktop: setiap interval memakai satu thread tidur; thread interval yang dibatalkan baru keluar pada tick berikutnya (paling lama satu periode). `sleep` native sudah bisa diinterupsi (R2). | Boros untuk banyak timer | **Selesai** (Fase 2, ADR-013): satu thread `nusa-timer` dengan coalescing; E2E: 21 interval → 1 thread |
| P8 | Kunci asal webview (navigasi, jendela baru, IPC) dan pencegatan tautan eksternal baru diverifikasi di WebKitGTK (Linux). | Windows (WebView2) dan macOS (WKWebView) lolos build, tetapi belum dijalankan; perilaku `about:blank`/URI IPC bisa berbeda | Terbuka (lihat P4) |
| P9 | Kunci asal memakai *trust on first use*: URL pertama yang terlihat dianggap asal halaman. | Aman selama navigasi awal berasal dari HTML renderer (selalu, saat ini). Halaman protokol kustom (`nusa://`) akan memberi asal yang pasti | Terbuka (ADR-014) |
| P10 | URI IPC di WebKitGTK adalah URI main frame, bukan frame pengirim. | Pemeriksaan IPC tidak bisa membedakan iframe; pertahanan utama adalah pemblokiran navigasi iframe asing | Terbuka (batasan wry) |
| P11 | Storage desktop menulis ulang seluruh file pada setiap `set`/`remove`. | O(ukuran data) per tulis; cocok untuk data kecil (ADR-009) | Terbuka |
| P12 | `permission()` memakai `navigator.permissions.query`, yang tidak mengenal semua nama di semua browser (mis. `clipboard-read` di Firefox/Safari). | Hasilnya `Prompt` (bukan error) bila tidak bisa ditanyakan | Terbuka |
| P13 | Kebijakan `style` adalah denylist vektor skrip yang dikenal, bukan sanitasi CSS. | Dulu `url()` ke domain luar diizinkan (ADR-016). **Phase 2/ADR-024:** CSS divalidasi tokenizer; resource eksternal default-deny dan origin harus di-allowlist. | **Selesai Phase 2 (ADR-024)**; sisa CSP ketat/`eval` di SF-07 |

## Backlog prioritas (review pra-Fase 4)

Direkomendasikan, tidak memblokir Fase 4.

| # | Area | Yang perlu dikerjakan | Terkait |
|---|---|---|---|
| B1 | Router | Tes query kompleks (kunci berulang, tanpa `=`, `%` rusak), encoding campuran, redirect berantai sampai batas 16, nested di dalam nested | ADR-015 |
| B2 | SSR | Tes isolasi antar-route (`render_route` berurutan dan bersarang), escaping metadata, kombinasi `TrustedHtml`/`TrustedCss` | ADR-016, P13 |
| B3 | Renderer | Rincian kegagalan per patch (indeks/op) di `RenderError`, bukan hanya jumlah; diagnostik yang sama di web dan native | ADR-005, C20 |
| B4 | TestApp | ~~Assertion yang nyaman, selektor bertingkat/atribut lengkap, tes cleanup per komponen~~ **Selesai di Fase 4** (assert_*, selektor gabungan/keturunan/anak, jam palsu `advance`, tes cleanup per komponen) | C21 |
| B5 | Device | Uji capability di WebKitGTK (E2E desktop) dan WebView2 | P5, P8 |
| B6 | WASM | Analisis ukuran (twiggy), opsi fitur untuk router/device/testing | C22 |
| B7 | Error handling | Pola error dan pesan diagnostik seragam antar-platform (`http::Error`, `DeviceError`, `StorageError`, `WebError`) | — |

## Tooling & proses

| # | Masalah | Dampak / bukti | Status |
|---|---|---|---|
| T1 | Live reload memuat ulang aplikasi; state di memori hilang. | | Terbuka |
| T2 | Repo GitHub memakai objek SHA-256; `actions/checkout` tidak mendukungnya, sehingga CI memakai checkout manual. | | Terbuka (workaround) |
| T3 | `actions/setup-node@v4` memakai Node.js 20 yang sudah usang (peringatan GitHub). | Belum menyebabkan kegagalan | Terbuka |
| T4 | Benchmark di VM bersama bising (±25%); belum ada regression budget otomatis. | | Terbuka |
| T5 | `diag::warn_once` hanya mengingat 1.000 pesan berbeda per thread. | Setelah itu pesan baru tidak dilaporkan | Terbuka (disengaja) |
| T6 | Tes compile-fail (`trybuild`) membandingkan teks error rustc; versi rustc baru bisa mengubah teks tanpa ada bug. | CI gagal hanya di `compile_fail` | Terbuka: perbarui dengan `TRYBUILD=overwrite cargo test -p transcendence --test compile_fail` |
| T7 | `TestApp` memasang penjadwal timer per thread; dua `TestApp` aktif di satu thread berbagi jam palsu (yang terakhir mengambil alih interval baru). | Tes Rust standar memakai thread per tes | Terbuka (disengaja, ADR-017) |
| T8 | `transcendence doctor` belum memeriksa Android/iOS secara mendalam (versi NDK, `cargo-mobile2`, simulator, penandatanganan). | Hanya env var dan target Rust | Terbuka (menunggu Fase mobile) |
| T9 | `transcendence dev` desktop mengawasi folder kerja saja; perubahan pada crate path-dependency di luar folder (mis. repo Nusa sendiri) tidak memicu build. | | Terbuka |
| T10 | Tes waktu nyata `timers::one_thread_drives_many_timers_at_their_own_rate` bergantung pada penjadwalan OS; runner macOS CI pernah hanya memberi 7 tick 10 ms dalam 400 ms (CI 47611231692). | Batas bawah dilonggarkan (≥ 3); batas atas dan urutan relatif tetap ketat | Terbuka (pantau) |
| T11 | CLI panic "failed printing to stdout: Broken pipe" (kode 101) bila stdout/stderr ditutup pembacanya, mis. `transcendence info \| head -1` (ada sejak Fase 4; vault KB-14). | Semua output CLI lewat `outln!`/`errln!` (`src/out.rs`): hanya `BrokenPipe` yang diabaikan; error tulis lain dilaporkan sekali ke stderr dan kode keluar 0 menjadi 1. Tes `tests/broken_pipe.rs` (pipe ditutup sebelum proses berjalan; `/dev/full` di Linux) dan unit test `out::tests` | Diperbaiki |

## Temuan audit eksternal (2026-12-10)

Audit independen atas basis komit `a192aae` menghasilkan 15 temuan
(AUD-01..AUD-15). Sev: **T** = tinggi (blokir publish), **M** = menengah,
**L** = rendah, **I** = info. Remediasi dijalankan bertahap di cabang
`audit/remediasi-2026-12` dan tabel ini diperbarui seiring berjalan.

| ID | Sev | Lokasi | Temuan | Status |
|---|---|---|---|---|
| AUD-01 | T | resource.rs (csp) | CSP masih `unsafe-inline` + `unsafe-eval` (SF-07); satu-satunya celah eksekusi skrip yang disengaja. | **Dikurangi + teks publik dijaga** (Fase 5): skrip muat-ulang dev server tidak lagi inline (eksternal `/__nusa/reload.js`, same-origin), frasa CSP yang jujur diwajibkan di teks crates.io/README ([csp.md](csp.md), runbook Langkah 0). Penghapusan penuh `'unsafe-inline'`/`'unsafe-eval'` tetap pada refactor SF-07/D15-c pasca-rilis sesuai jadwal audit. |
| AUD-02 | T | cli/serve.rs | Dev server tanpa validasi header Host (SF-10, DNS rebinding) + thread per koneksi tanpa batas. | **Selesai** (Fase 5): header Host wajib loopback `localhost`/`127.0.0.1(:port)`, lainnya ditolak **421** (resep R4); jumlah koneksi aktif dibatasi 64, kelebihan langsung **503** tanpa thread baru. Unit test: `host_validation`, `bad_host_gets_421_good_host_gets_200`, `connection_slot_guard`. |
| AUD-03 | T | .github/workflows | ci.yml dan supply-chain.yml tanpa blok `permissions`; action dipatok tag bukan SHA (A-01/A-02); token di URL remote checkout (A-03). | **Selesai** (Fase 3): `permissions: contents: read` di level ketiga workflow, semua action dipatok commit SHA penuh. Token pada checkout manual tetap diperlukan untuk checkout SHA-256 (T2), tetapi dampaknya kini minimal karena token hanya baca. |
| AUD-04 | T | Cargo.toml (native + facade) | Dokumentasi docs.rs kemungkinan gagal build untuk `transcendence-native` dan `transcendence` (tao/wry butuh GTK). | **Selesai** (Fase 4): blok `[package.metadata.docs.rs]` pada kedua crate — target `wasm32-unknown-unknown` (renderer web yang dikompilasi), native tambah `no-default-features` agar `http`/ureq terlewat. Pantau build docs.rs pertama di hari rilis (Langkah 4 runbook). |
| AUD-05 | M | crates.io | Keenam nama tersedia tetapi tidak dicadangkan; risiko name-squatting sebelum hari-H. | **Selesai** (Fase 4): runbook [publish-runbook.md](publish-runbook.md) — crates.io tidak bisa mencadangkan nama tanpa publish, mitigasinya cek ulang 404 pada hari-H (Langkah 1) dan publish sesegera mungkin setelah pra-syarat. |
| AUD-06 | M | native/origin.rs | Origin pinning TOFU + IPC main-frame baru terverifikasi di WebKitGTK (SF-11, P8-P10). | Terbuka (butuh pengujian runtime; lihat P8) |
| AUD-07 | M | platform | Windows/macOS baru build + unit test; runtime belum pernah diuji (P4). | Terbuka (butuh pengujian runtime; lihat P4) |
| AUD-08 | L | core/wire.rs | Docstring menyebut versi "0.3" padahal workspace 0.1.0. | **Selesai** (Fase 4): docstring `decode_event` kini "Sejak 0.1" (R6). |
| AUD-09 | L | core/js/nusa.js | Lapis kedua JS tidak menerapkan ResourcePolicy (bergantung CSP meta); batasan untuk renderer pihak ketiga belum didokumentasikan. | **Selesai** (Fase 6): batasan didokumentasikan di [ADR-024](adr/024-resource-policy-csp.md) (bagian "Batasan lapis JS") — renderer pihak ketiga wajib menyuntik meta CSP sendiri. |
| AUD-10 | L | native lib.rs | `mailto:` lolos dengan `%0d%0a` ter-encode (injeksi header klien mail); dekode lalu tolak karakter kontrol. | **Selesai** (Fase 6): `check_open_url` kini mendekode persen dan menolak bila hasilnya memuat karakter kontrol (`<0x20` / `0x7f`); unit test baru untuk `%0d%0a`, `%0A`, dan persen non-kontrol. |
| AUD-11 | L | native lib.rs | `data_dir(app_id)` tanpa sanitasi segmen (`..` lolos). | **Selesai** (Fase 6): `safe_data_segment` menolak segmen berbahaya (hasil `..`, `.`, kosong, bukan awalan alfanumerik) dengan fallback `app`; karakter ilegal dipetakan ke `_`. Unit test: `data_dir_sanitizes_dangerous_segments`. |
| AUD-12 | M | repo root | Belum ada SECURITY.md, CONTRIBUTING.md, template issue; belum ada jalur laporan kerentanan privat. | **Selesai** (Fase 2, komit 8a60016) |
| AUD-13 | M | seluruh UX | Semua teks pengguna berbahasa Indonesia; perlu keputusan bahasa (EN/dwibahasa) sebelum menghadap audiens global. | **Diputuskan** (Fase 6, [ADR-025](adr/025-language-policy.md), resep R7): README/description EN + `README.id.md`, pesan runtime ID untuk 0.1.0 dengan catatan di README, migrasi pesan error ke EN di 0.2.0. Eksekusi terjemahan terjadwal pada Langkah 0 runbook pra-publish. |
| AUD-14 | I | Cargo.toml workspace | Lockstep `=0.1.0`: setiap rilis = 6 publish berurutan; yank satu crate memengaruhi seluruh set. | **Selesai** (Fase 4): dicatat di [publish-runbook.md](publish-runbook.md) (konteks AUD-14, urutan publish, kebijakan yank). |
| AUD-15 | I | repo | Nama repo `nusa-framework-` (hyphen akhir) janggal; description/topics belum optimal. | Terbuka (aksi pengaturan GitHub, bukan komit) |

## Di luar cakupan 1.0 (disengaja)

* SSR tanpa hydration/streaming (ADR-006).
* `Signal` hanya untuk thread UI (`!Send`).
