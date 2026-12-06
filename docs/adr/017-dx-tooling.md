# ADR-017: Tooling pengembang (CLI, diagnostik, utilitas tes)

Status: **Accepted** (diimplementasikan di Fase 4, 2026-12-06).

## Konteks

Baseline pra-Fase 4 (docs/audit/baseline.md) menemukan:
* CLI menerima argumen apa saja dengan kode keluar 0;
* Cargo.toml dibaca per baris;
* `cargo metadata` diurai dengan `split`;
* watcher polling;
* tidak ada `doctor`;
* versi `wasm-bindgen` yang tidak cocok tidak terdeteksi;
* template tanpa tes;
* `TestApp` tanpa selektor bertingkat, assertion, dan jam untuk interval.

Handoff §3.9 juga meminta keputusan tentang `nusa.toml`.

## Keputusan

### CLI

1. **Dependensi CLI.** CLI boleh memakai dependensi (`toml`, `serde_json`, `notify`, `ctrlc`). Dependensi ini hanya ada di `nusa-cli`, bukan di crate runtime. Ukuran aplikasi pengguna tidak berubah.
2. **Kode keluar.**

   | Kode | Arti |
   |---|---|
   | 0 | berhasil |
   | 1 | perintah gagal |
   | 2 | pemakaian salah: perintah atau flag tak dikenal, nilai hilang atau tidak valid, argumen berlebih |
   | 130 | Ctrl+C |

   Setiap error boleh membawa `saran:` berupa langkah perbaikan konkret, misalnya perintah `cargo install ... --version X --locked` yang tepat. Salah ketik perintah diberi usulan (jarak edit ≤ 2).
3. **Argumen ketat.** Parser buatan sendiri (`args.rs`, ±100 baris) dipilih alih-alih `clap`, agar waktu build CLI dan pesan berbahasa Indonesia tetap terkendali. Argumen setelah `--` hanya diterima `nusa test`, yang meneruskannya ke `cargo test`.
4. **Membaca proyek.** Cargo.toml dan Cargo.lock diurai dengan `toml`, dan `cargo metadata --no-deps --offline` dengan `serde_json`. Root workspace tanpa `[package]` memberi error yang menyebut anggotanya.
5. **Watcher.**
   * `nusa dev` memakai notifikasi filesystem (`notify`: inotify, FSEvents, ReadDirectoryChangesW).
   * Ia kembali ke polling 500 ms bila notifikasi gagal, atau bila `--poll` dipakai (mis. folder jaringan atau Docker bind mount).
   * Debounce 200 ms.
   * `target/`, `dist/`, `node_modules/`, dan path tersembunyi diabaikan.
6. **Perintah baru.**
   * `doctor` memeriksa toolchain. Kegagalan untuk host atau web menghasilkan kode 1. Android/iOS hanya peringatan, karena masih experimental (ADR-007).
   * `info` menampilkan ringkasan proyek.
   * `test` menjalankan `cargo test`.
   * `clean` menghapus `dist/` dan menjalankan `cargo clean -p` untuk host dan wasm32.
   * `build desktop` ditambahkan.
   * `build`/`dev` untuk `android`/`ios` gagal dengan pesan yang menyebut prasyarat dan status experimental. Perintah mobile tidak dirilis sebelum backend dan toolchain terbukti.
7. **Template `nusa new`.**
   * Isinya `view!`, fungsi `app()` yang dipakai bersama oleh `main` dan tes `TestApp`, README, dan `[workspace]` kosong, agar proyek berdiri sendiri.
   * Sumber `nusa` dicari berurutan: `--nusa-path`, lalu `NUSA_PATH`, lalu repo tempat CLI dibangun, lalu versi crates.io (dengan peringatan).
8. **Tidak ada `nusa.toml`.**
   * Semua yang dibutuhkan CLI sudah ada di Cargo.toml: nama paket, profil, target.
   * Opsi yang ada (`--port`, `--release`, `--poll`) adalah pilihan per perintah, bukan konfigurasi proyek.
   * File konfigurasi kedua akan menambah sumber kebenaran tanpa kebutuhan nyata.
   * Bila nanti dibutuhkan (mis. ikon dan metadata bundle mobile), keputusan ini ditinjau ulang lewat ADR baru, dengan memakai `[package.metadata.nusa]` di Cargo.toml lebih dulu.

### TestApp

9. **Selektor.**
   * Didukung: `tag`, `*`, `#id`, `.kelas`, `[attr]`, `[attr=nilai]` (dengan atau tanpa kutip), gabungannya, keturunan (spasi), dan anak (`>`).
   * Selektor di luar itu membuat tes panic dengan pesan "selektor ... tidak valid", alih-alih diam-diam tidak cocok.
   * Pseudo-class dan daftar (`a, b`) sengaja tidak didukung.
10. **Assertion.** `assert_text`, `assert_attr`, `assert_exists`, `assert_missing`, dan `assert_count` memakai `#[track_caller]`. Pesannya memuat selektor, nilai yang diharapkan dan yang sebenarnya, serta HTML aplikasi (dipotong di 4.000 byte pada batas karakter).
11. **Jam palsu.**
    * `TestApp` memasang penjadwal timer thread ini: `interval` hanya berjalan saat `advance(ms)` dipanggil.
    * Interval dijalankan berurutan menurut waktu jatuh tempo, lalu urutan pembuatan, dengan `settle` setelah tiap tick.
    * Tes jadi deterministik tanpa `sleep`.
    * Konsekuensinya: satu `TestApp` aktif per thread (aturan yang sama dengan renderer platform).

### Macro `view!`

12. Grammar didokumentasikan di `docs/view-macro.md`. Diagnostik menunjuk token yang salah, dan dijaga oleh 12 compile-fail test (`trybuild`) serta unit test span.

## Konsekuensi

* Skrip yang mengandalkan kode keluar 0 untuk argumen salah akan gagal. Ini disengaja, dan dicatat di migrasi.
* Pesan `trybuild` bergantung pada versi rustc. Bila CI gagal hanya karena teks rustc berubah, perbarui `.stderr` dengan `TRYBUILD=overwrite`.
* `TestApp` yang dibuat bersamaan di satu thread berbagi penjadwal timer. Yang terakhir dibuat menerima interval baru.
