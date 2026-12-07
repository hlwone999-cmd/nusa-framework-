# ADR-023: Notice pihak ketiga per target (`transcendence licenses`, TD-37)

Status: **Accepted untuk Tahap 0–4** (keputusan pemilik TD-37 K2–K7,
2026-12-07; implementasi menunggu review PR). K1 (objc2 / Apple SDK)
**belum terselesaikan**: target Apple diblokir.

## Konteks

Executable yang dibangun dengan Transcendence me-link puluhan crate pihak
ketiga (MIT, Apache-2.0, BSD, ISC, MPL-2.0, CDLA-Permissive-2.0, BSL-1.0, ...),
pustaka standar Rust, dan di Windows MSVC biner SDK Microsoft WebView2. Audit
TD-37 menemukan bahwa notice tidak bisa dibuat dari metadata saja: 15 crate tidak
membawa berkas lisensi, beberapa berkas tidak dikenali alat, label `MIT` crate
`webview2-com-sys` tidak mencakup biner Microsoft, dan lisensi crate objc2 belum
jelas (K1).

## Keputusan

1. **Perintah opsional `transcendence licenses`** (K6) membuat notice untuk
   paket + target yang dipilih. `transcendence build` tidak berubah.
2. **cargo-about 0.9.3 dipatok** (K5) dengan `--fail --locked --offline` dan
   kebijakan `crates/transcendence-cli/licenses/about.toml` (diterima = `allow`
   di `deny.toml`, diuji). `--offline` membuat hasil tidak bergantung pada
   pengambilan teks dari jaringan.
3. **Validasi sendiri di atas cargo-about.** Spike menunjukkan cargo-about 0.9.3
   hanya memberi WARN dan keluar dengan kode 0 bila checksum klarifikasi salah,
   lalu memakai teks SPDX generik (`<year> <copyright holders>`). CLI karena itu
   gagal (kode 1) bila: WARN checksum muncul; teks lisensi crate ter-link tidak
   berasal dari berkas; klarifikasi tidak diterapkan; ada placeholder; crate
   ter-link tidak ada di hasil; teks dipatok dipakai untuk versi yang belum
   diverifikasi; crate objc2 ter-link; komponen MPL-2.0 tidak punya checksum
   Cargo.lock; biner WebView2 tidak cocok dengan NuGet 1.0.3800.47 (K2).
4. **Pemisahan graf.** Komponen = `cargo tree -e normal,no-proc-macro --target`.
   Proc-macro dan dependensinya masuk appendix tanpa teks; build-dependency
   tidak ikut. Paket `publish = false` (aplikasi sendiri) bukan pihak ketiga.
5. **Bagian manual:** sumber MPL-2.0 (URL `.crate` crates.io + SHA-256
   Cargo.lock, K3); `LICENSE.txt` + `NOTICE.txt` Microsoft WebView2 SDK
   1.0.3800.47 untuk `*-windows-msvc` (K2); notice pustaka standar Rust dari
   toolchain yang dipakai (`share/doc/rust/COPYRIGHT-library.html`, komponen
   `rustc`). Teks CDLA-Permissive-2.0 lengkap berasal dari paket
   `webpki-roots` sendiri (K4).
6. **Target:** hanya `x86_64-unknown-linux-gnu`, `x86_64-pc-windows-msvc`,
   `wasm32-unknown-unknown` (yang diaudit). Target Apple ditolak dengan pesan K1;
   target lain ditolak sebagai "belum diaudit".
7. **Arsip CLI** memuat `THIRD-PARTY-LICENSES.md`; verifikasi rilis menghasilkan
   ulang dan membandingkannya byte-per-byte (notice hilang/usang = gagal). Arsip
   CLI macOS tidak dibuat dan artefak macOS apa pun ditolak (K1); macOS tetap
   dibangun dan diuji di CI (K7). Toolchain rilis dipatok karena notice
   pustaka standar bergantung pada versi toolchain: awalnya 1.97.0, sejak
   2026-12-07 **1.100.1** (lihat "Pembaruan" di bawah). `RELEASE_STD_NOTICE_SHA256`
   mematok berkas notice yang sudah diverifikasi (`scripts/check-std-notice.sh`).

## Integrasi cargo-about tanpa instalasi manual

| Opsi | Untung | Rugi |
|---|---|---|
| A. Wajib pasang manual | sederhana | melanggar syarat "tanpa instalasi manual" |
| B. cargo-about sebagai library di dalam CLI | satu executable | ±200 crate baru di CLI (notice, audit, MSRV 1.88/edition 2024, ukuran), API library tidak stabil |
| C. Implementasi sendiri | tanpa alat luar | mengulang deteksi lisensi yang rumit; risiko salah lebih besar |
| **D. Alat eksternal dipatok, dipasang otomatis** | graf CLI tidak berubah; versi pasti; pengguna tidak perlu langkah manual | pemasangan pertama butuh jaringan dan ±beberapa menit kompilasi |

Dipilih **D**: `cargo-about 0.9.3` dicari di PATH, lalu di
`$CARGO_HOME/transcendence-tools/cargo-about-0.9.3`; bila tidak ada, CLI
menjalankan `cargo install cargo-about --version =0.9.3 --locked --features cli
--root <folder itu>` setelah mencetak pemberitahuan (tidak menyentuh
`~/.cargo/bin`). `--no-install` mematikan pemasangan (dipakai CI dan tes).
SHA-256 ditulis sendiri (`src/sha256.rs`, diuji vektor NIST) agar graf CLI
tidak bertambah.

## Konsekuensi

* Notice CLI dan aplikasi pengguna dibuat dari graf aktual per target, bukan
  berkas statis.
* Kenaikan versi `webview2-com*`/`dlopen2*` atau perubahan berkas lisensi
  windows-rs/`dpi`/`dunce` membuat perintah gagal sampai teks diverifikasi ulang.
* Dependensi aplikasi pengguna di luar kebijakan membuat perintah gagal;
  `--config <about.toml>` memungkinkan kebijakan sendiri (tetap divalidasi).
* Tidak ada notice untuk Apple sampai K1 diputuskan; setelah itu: patok teks
  objc2 hulu (checksum), tambah klarifikasi, buka target Apple, balik tesnya.
* Ini bukan nasihat hukum; library sistem yang di-link dinamis (WebKitGTK/GTK,
  WebView2 Runtime) tidak dibundel dan tidak dicakup.

## Pembaruan 2026-12-07: toolchain rilis 1.97.0 → 1.100.1

- `COPYRIGHT-library.html` diambil dari tarball `rustc` resmi
  (`static.rust-lang.org`, SHA-256 tarball dicocokkan dengan
  `channel-rust-<versi>.toml`) untuk `x86_64-unknown-linux-gnu` dan
  `x86_64-pc-windows-msvc`. Linux dan Windows identik di tiap versi:
  1.97.0 `0a65bb74…47968ed` (279.302 byte), 1.100.1 `62655634…be18799`
  (1.512.515 byte).
- Isi berubah: bagian "Out-of-tree dependencies" dari 25 menjadi 141 crate.
  Semua nama crate di 1.97.0 tetap ada (versi lebih baru); tambahannya
  mencakup dependensi alat/tes di pohon library hulu (mis. clap, serde,
  quickcheck, wit-*). Bagian "In-tree files" menyusun ulang entri Unicode di
  `library/core/src/unicode`. Ekspresi lisensi baru di berkas itu antara lain
  `Unlicense OR MIT`, `Apache-2.0 OR BSL-1.0`, `BSD-2-Clause` (`syscalls`), dan
  `Apache-2.0` (`similar`). `MPL-2.0` (`fortanix-sgx-abi`) sudah ada di 1.97.0.
  Notice ini direproduksi apa adanya dari hulu; daftar `accepted` tidak
  berlaku untuknya.
- Konversi HTML → teks diuji: isi teks identik dengan HTML (spasi diabaikan)
  dan ke-141 crate tercakup (tes `toolchain_std_notice_converts_losslessly`).
  `THIRD-PARTY-LICENSES.md` CLI Linux tumbuh dari ±290 KB menjadi ±1,46 MB.
- Job `verify` (paket `.crate`) juga dipatok ke `RELEASE_TOOLCHAIN`
  (sebelumnya `stable` mengambang).
- MSRV tidak berubah (1.92).
