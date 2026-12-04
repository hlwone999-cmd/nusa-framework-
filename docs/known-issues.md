# Masalah yang diketahui

Angka benchmark di sini diambil dari [docs/audit/baseline.md](audit/baseline.md) (bagian
"Pra-Fase 1", dua run, median dalam ms). Mesinnya VM bersama dengan noise hingga ±25%,
jadi angka ditulis sebagai rentang.

Status: **Terbuka** · **Fase 1** = dijadwalkan di Fase 1 · **Selesai** = diperbaiki
(baris dipertahankan sebagai riwayat, dengan referensi perbaikannya).

## Core engine

| # | Masalah | Dampak / bukti | Status |
|---|---|---|---|
| C1 | Tidak ada patch `InsertBefore`; keyed diff hanya bisa memindah ke akhir (`Append`). | prepend 1 ke 10.000: 17,3–18,1 · hapus tengah: 17,0–22,6 · tukar 2: 18,0–23,8 (vs append 14,3–14,9) | Fase 1 (evaluasi) |
| C2 | Render selalu dari fungsi render akar; tidak ada dependency tracking per komponen. | ubah 1 dari 10.000 tanpa memo: 17,0–22,8; dengan memo: 5,1–7,4 | Fase 1 |
| C3 | Belum ada `computed`, `effect`, `batch`. | Turunan state dihitung ulang di setiap render | Fase 1 |
| C4 | Belum ada lifecycle komponen (mount/cleanup/unmount) dan owner scope per komponen; hanya lifecycle aplikasi (`dispose`). | Sumber daya per komponen harus dibersihkan manual | Fase 1 |
| C5 | Sinyal yang dibuat di luar scope runtime ("detached") menaikkan epoch global: **semua** runtime di thread itu merender ulang. | Hanya relevan bila >1 runtime per thread | Fase 1 |
| C6 | Sinyal route global per thread: setiap runtime merender ulang saat route berubah, dan `navigate()` memengaruhi semua runtime. | Idem | Fase 1 |
| C7 | Antrean perintah (`Navigate`, `Eval`) global per thread; runtime mana pun yang flush lebih dulu ikut mengirim perintah runtime lain. | Idem | Fase 1 |
| C8 | Task dan interval tidak terikat ke runtime/komponen; pembatalan hanya manual (`abort`/`cancel`) atau global (`task::shutdown`). Unmount tidak membatalkan apa pun. | Task bisa terus berjalan untuk UI yang sudah hilang | Fase 1 |

## Platform

| # | Masalah | Dampak / bukti | Status |
|---|---|---|---|
| P1 | WebKitGTK macet pada `history.pushState` di halaman `load_html`; route desktop tidak disimpan di URL. | Ditangani dengan `urlSync=false` | Terbuka (workaround) |
| P2 | Android/iOS belum dibuktikan (build → install → runtime). Build Android dengan fitur `http` butuh clang NDK untuk `ring`. | Mobile berstatus experimental | Terbuka (butuh mesin NDK/Xcode) |
| P3 | `open_url` belum didukung di mobile; tombol back fisik Android belum ke router. | | Terbuka |
| P4 | Windows dan macOS: lulus build/tes di CI, tetapi aplikasi belum dijalankan dengan jendela sungguhan. | | Terbuka |
| P5 | Notifikasi, geolokasi, getar belum diuji otomatis; clipboard desktop hanya diverifikasi "melaporkan sukses". | | Terbuka |
| P6 | Web: hanya satu aplikasi per halaman (`WebError::AlreadyMounted`), karena interpreter memakai `window.nusa`. | | Terbuka |
| P7 | Desktop: setiap interval memakai satu thread tidur. | Boros untuk banyak timer | Terbuka |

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
