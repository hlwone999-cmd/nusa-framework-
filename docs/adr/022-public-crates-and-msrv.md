# ADR-022: Enam crate publik dan hasil uji MSRV

Status: **Accepted** untuk butir 1 (keputusan D11 pemilik proyek, 2026-12-06).
Butir 2 (nilai MSRV) **Proposed**: rekomendasi berdasarkan pengujian, menunggu
persetujuan pemilik sebelum `rust-version` ditulis di `Cargo.toml`.

## Konteks

ADR-018 membuat crate implementasi (`-core`, `-macros`, `-web`, `-native`) ikut
dipublikasikan karena crates.io mewajibkan semua dependensi `transcendence` ada
di registry. Keputusan itu diambil engineer dan dicatat sebagai D11 untuk
ditinjau pemilik, bersama MSRV yang belum diketahui (hanya rustc 1.97.0 yang
teruji).

## Keputusan

1. **Keenam crate menjadi package publik**: `transcendence`,
   `transcendence-core`, `transcendence-macros`, `transcendence-web`,
   `transcendence-native`, `transcendence-cli`. Aplikasi hanya bergantung pada
   `transcendence`; crate lain berlabel "crate implementasi" di deskripsi dan
   README-nya, tanpa jaminan stabilitas API terpisah. Tidak ada `publish = false`
   di keenamnya; contoh dan fixture E2E tetap `publish = false`.
2. **MSRV tidak ditebak.** Diuji dengan toolchain lama terhadap `Cargo.lock`
   repo (2026-12-06):

   | Toolchain | Cakupan | Hasil |
   |---|---|---|
   | 1.97.0 | seluruh pemeriksaan (baseline) | lulus |
   | **1.92.0** | `cargo test --workspace --locked`; `cargo check -p transcendence-web -p transcendence --target wasm32-unknown-unknown`; `cargo build -p transcendence-cli` | **lulus: 211 lulus, 0 gagal, 1 ignored** (termasuk tes `trybuild`) |
   | 1.91.0 | `cargo check --workspace --all-targets --locked` | **ditolak Cargo**: `atk`, `cairo-rs`, `gdk`, `gio`, `glib`, ... (gtk-rs 0.19/0.22, dependensi Linux dari `tao`/`wry`) `requires rustc 1.92` |
   | 1.91.0 | `cargo test -p transcendence-cli` / `-p transcendence-core -p transcendence-macros` | lulus (CLI 28 + 5; core 128 + 15; macros 5) |
   | 1.80.0 | `cargo check --workspace` | gagal: manifest dependensi memakai edition 2024 (`cairo-sys-rs`) |
   | 1.82.0, 1.85.0 | `transcendence-core` sendirian (disalin ke luar workspace, tanpa dependensi) | lulus 128 + 15 |
   | 1.80.0 | `transcendence-core` sendirian | gagal: `Option::is_none_or` (stabil sejak 1.82) |

   Batas per crate yang terukur:
   * `transcendence`, `transcendence-native` (desktop Linux) dan workspace: **1.92**
     (dibatasi `rust-version` gtk-rs);
   * `transcendence-cli`: **1.91** (`notify` 9 `rust-version = 1.91`; tes integrasi
     memakai `std::io::pipe`, stabil 1.87);
   * `transcendence-core`: **1.82** (kode sendiri; 1.81 tidak diuji, `is_none_or`
     belum stabil di sana);
   * `transcendence-macros`: dependensinya (`proc-macro2`, `quote`) 1.71; batas
     kode sendiri **tidak diuji** di bawah 1.91.

   **Rekomendasi (menunggu persetujuan):** satu MSRV untuk keenam crate,
   `rust-version = "1.92"` di `[workspace.package]`, karena rilis lockstep
   (ADR-018) dan crate facade menarik `transcendence-native` di desktop. Bila
   disetujui, tambahkan job CI yang menjalankan `cargo test --workspace --locked`
   dengan 1.92.0 agar MSRV tidak naik diam-diam.

## Batasan pengujian

* Diuji di Linux x86_64 saja. Windows/macOS memakai dependensi lain (WebView2,
  WKWebView); `rust-version` tertinggi di seluruh `Cargo.lock` (semua platform)
  adalah 1.92, tetapi kompilasi Windows/macOS dengan 1.92 **belum** dijalankan.
* Hasil berlaku untuk versi dependensi di `Cargo.lock`. Pengguna yang me-resolve
  ulang bisa mendapat versi dependensi lebih baru dengan `rust-version` lebih
  tinggi; resolver Cargo ≥ 1.84 memilih versi yang cocok dengan `rust-version`
  bila field itu dideklarasikan.
* 1.91 ditolak oleh pemeriksaan `rust-version` Cargo, bukan karena error
  kompilasi; tidak ada uji `--ignore-rust-version`.

## Konsekuensi

* Publish (masih butuh persetujuan terpisah) akan mengunggah enam crate.
* Sampai `rust-version` dideklarasikan, Cargo tidak memperingatkan pengguna
  dengan toolchain < 1.92; mereka mendapat error dari dependensi gtk-rs.
* Identifier internal `nusa` lain (dulu butir ketiga D11) **tidak** termasuk
  keputusan ini dan tetap terbuka.
