# Masalah yang diketahui

| # | Area | Masalah | Dampak | Rencana |
|---|---|---|---|---|
| 1 | VDOM | Tidak ada patch `InsertBefore`; prepend/hapus di tengah daftar ber-key memindahkan banyak node. | prepend 1 ke 10.000 ≈ 21 ms, hapus tengah ≈ 26 ms (docs/benchmark.md) | P1 |
| 2 | Router | Sinyal route global per thread: setiap runtime di thread yang sama dirender ulang saat route berubah. | Hanya relevan bila >1 runtime per thread | P1 (ADR-001) |
| 3 | Desktop | WebKitGTK macet pada `history.pushState` di halaman `load_html`; route native tidak disimpan di URL. | Tombol back webview tidak dipakai di desktop | Ditangani (`urlSync=false`) |
| 4 | Mobile | Android/iOS belum dibuktikan (build → install → runtime). Build Android dengan fitur `http` butuh clang NDK untuk `ring`. | Mobile berstatus experimental | Butuh mesin dengan NDK/Xcode (ADR-007) |
| 5 | Mobile | `open_url` belum didukung; tombol back fisik Android belum ke router. | | P1 |
| 6 | Perangkat | Notifikasi, geolokasi, getar belum diuji otomatis; clipboard desktop hanya diverifikasi "melaporkan sukses". | | P1 |
| 7 | Komponen | Belum ada lifecycle komponen (mount/unmount hook); hanya lifecycle aplikasi (`dispose`). | | ADR-002 (Proposed) |
| 8 | Live reload | Memuat ulang aplikasi; state di memori hilang. | | — |
| 9 | Windows/macOS | Dicek dengan `cargo check` di CI; belum dijalankan end-to-end. | | CI runner desktop |
