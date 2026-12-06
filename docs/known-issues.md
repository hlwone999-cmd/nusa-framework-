# Masalah yang diketahui

Angka benchmark di sini diambil dari [docs/audit/baseline.md](audit/baseline.md) (bagian
"Pra-Fase 1" dan "Fase 1", median dalam ms). Mesinnya VM bersama dengan noise hingga ±25%,
jadi angka ditulis sebagai rentang.

Status: **Terbuka** · **Fase 1** = dijadwalkan di Fase 1 · **Selesai** = diperbaiki
(baris dipertahankan sebagai riwayat, dengan referensi perbaikannya).

## Temuan review Fase 1 (commit d1861fd)

| # | Temuan | Perbaikan | Status |
|---|---|---|---|
| R1 (P0-01) | `computed()` memakai `current_owner()` tetapi tidak mendaftar ke owner; computed tetap menghitung ulang dan berlangganan setelah komponen/runtime di-dispose bila handle-nya masih disimpan. | Owner menyimpan `Weak` ke computed dan menghentikannya saat dispose: langganan ke sumber dan pengamat dilepas, fungsi tidak dijalankan lagi. `Computed::get()` setelah dispose mengembalikan nilai terakhir (beku); bila belum pernah dihitung, dihitung sekali tanpa pelacakan. `Computed::is_disposed()` ditambahkan. ADR-011 §2. | **Selesai** (branch `fase1/perbaikan-review`); menunggu review |
| R2 (P0-02) | `TaskHandle::abort()` membuang future, tetapi thread pekerja `sleep()`/`fetch()` native tetap berjalan dan bisa mengirim hasil. | `task::CancelToken` + `CancelGuard` (dibatalkan saat future di-drop). `sleep` menunggu di `Condvar` dan berhenti seketika; `fetch` memeriksa token sebelum koneksi dan di antara potongan body; pekerja tidak pernah mengirim hasil yang tidak dibutuhkan; `oneshot::Sender::send` membuang nilai bila penerima sudah hilang. ADR-004. Batasan best-effort: C15. | **Selesai** (branch `fase1/perbaikan-review`); menunggu review |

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
| C15 | `fetch` native: fase koneksi, pengiriman request, dan menunggu header di `ureq` tidak bisa diinterupsi. | Setelah task dibatalkan, pekerja bisa hidup sampai header tiba atau batas waktu 30 dtk; hasilnya dibuang. Diuji: `late_http_result_is_discarded_after_unmount` | Terbuka (best-effort, terdokumentasi) |
| C16 | `fetch` web tidak memakai `AbortController`: membatalkan task membuang future, tetapi browser tetap menyelesaikan request. | Hasil diabaikan; bandwidth tetap terpakai | Terbuka |

## Platform

| # | Masalah | Dampak / bukti | Status |
|---|---|---|---|
| P1 | WebKitGTK macet pada `history.pushState` di halaman `load_html`; route desktop tidak disimpan di URL. | Ditangani dengan `urlSync=false` | Terbuka (workaround) |
| P2 | Android/iOS belum dibuktikan (build → install → runtime). Build Android dengan fitur `http` butuh clang NDK untuk `ring`. | Mobile berstatus experimental | Terbuka (butuh mesin NDK/Xcode) |
| P3 | `open_url` belum didukung di mobile; tombol back fisik Android belum ke router. | | Terbuka |
| P4 | Windows dan macOS: lulus build/tes di CI, tetapi aplikasi belum dijalankan dengan jendela sungguhan. | | Terbuka |
| P5 | Notifikasi, geolokasi, getar belum diuji otomatis; clipboard desktop hanya diverifikasi "melaporkan sukses". | | Terbuka |
| P6 | Web: hanya satu aplikasi per halaman (`WebError::AlreadyMounted`), karena interpreter memakai `window.nusa`. | | Terbuka |
| P7 | Desktop: setiap interval memakai satu thread tidur; thread interval yang dibatalkan baru keluar pada tick berikutnya (paling lama satu periode). `sleep` native sudah bisa diinterupsi (R2). | Boros untuk banyak timer | Terbuka |

## Tooling & proses

| # | Masalah | Dampak / bukti | Status |
|---|---|---|---|
| T1 | Live reload memuat ulang aplikasi; state di memori hilang. | | Terbuka |
| T2 | Repo GitHub memakai objek SHA-256; `actions/checkout` tidak mendukungnya, sehingga CI memakai checkout manual. | | Terbuka (workaround) |
| T3 | `actions/setup-node@v4` memakai Node.js 20 yang sudah usang (peringatan GitHub). | Belum menyebabkan kegagalan | Terbuka |
| T4 | Benchmark di VM bersama bising (±25%); belum ada regression budget otomatis. | | Terbuka |
| T5 | `diag::warn_once` hanya mengingat 1.000 pesan berbeda per thread. | Setelah itu pesan baru tidak dilaporkan | Terbuka (disengaja) |

## Di luar cakupan 1.0 (disengaja)

* SSR tanpa hydration/streaming (ADR-006).
* `Signal` hanya untuk thread UI (`!Send`).
