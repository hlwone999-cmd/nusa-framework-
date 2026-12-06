# ADR-022: Enam crate publik dan hasil uji MSRV

Status: **Accepted** (keputusan pemilik proyek 2026-12-06): butir 1 (D11, enam
crate publik) dan butir 3 (MSRV 1.92). Butir 2 adalah dasar pengujiannya.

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

   Rekomendasi dari pengujian ini: satu MSRV untuk keenam crate, karena rilis
   lockstep (ADR-018) dan crate facade menarik `transcendence-native` di desktop.
3. **MSRV = Rust 1.92 untuk keenam crate** (disetujui pemilik 2026-12-06):
   * `rust-version = "1.92"` di `[workspace.package]`, diwarisi lewat
     `rust-version.workspace = true` di keenam crate publik (contoh dan fixture
     `publish = false` tidak mendeklarasikannya). Cargo 1.91 kini menolak dengan
     `transcendence-core@0.1.0 requires rustc 1.92` (diverifikasi lokal).
   * Job CI **"MSRV 1.92.0"** (`.github/workflows/ci.yml`, matriks
     ubuntu-24.04 / windows-latest / macos-latest) memasang toolchain 1.92.0
     persis, memastikan `rustc --version` = 1.92.0, lalu menjalankan
     `cargo test --workspace --locked` dan
     `cargo check -p transcendence-web -p transcendence --target wasm32-unknown-unknown --locked`.
     MSRV tidak boleh naik tanpa ADR baru; bila dependensi menuntut versi lebih
     tinggi, job ini gagal.

## Validasi per platform (toolchain 1.92.0)

Job CI "MSRV 1.92.0", run 47650038342 (push, commit `dfe7878`), 2026-12-06.
Setiap job mencetak `rustc 1.92.0 (ded5c06cf 2025-12-08)`.

| Platform (runner) | `cargo test --workspace --locked` | `cargo check` wasm32 (`-web`, facade) | Job |
|---|---|---|---|
| Linux x86_64 (ubuntu-24.04, WebKitGTK 4.1) | lulus: 211 lulus, 0 gagal, 1 ignored | lulus | 146083738182 |
| Windows x86_64 MSVC (windows-latest, WebView2) | lulus: 211 lulus, 0 gagal, 1 ignored | lulus | 146083738192 |
| macOS arm64 (macos-latest, WKWebView) | lulus: 211 lulus, 0 gagal, 1 ignored | lulus | 146083738147 |

Lokal (Linux x86_64): `RUSTFLAGS=-D warnings cargo +1.92.0 test --workspace --locked`
211/0/1, cek wasm32 lulus; `cargo +1.91.0 check -p transcendence-core --locked`
ditolak (`requires rustc 1.92`).


### Pembaruan 2026-12-06: setelah merge PR #2 (KB-14) dan PR #4 (rantai pasok)

`main` (`524fcc7`) di-merge ke branch MSRV. Kode baru dari PR #2 (`out.rs`, tes
`broken_pipe.rs`) juga harus lulus di 1.92.0. Lokal (Linux x86_64,
`RUSTFLAGS=-D warnings`): `cargo +1.92.0 test --workspace --locked` **225/0/1**,
cek wasm32 lulus, 1.91.0 tetap ditolak. Keenam `.crate` hasil `cargo package`
memuat `rust-version = "1.92"`. Hasil job CI "MSRV 1.92.0" per platform untuk
commit ini dicatat di run CI PR #3.

## Batasan pengujian

* Uji toolchain lama (butir 2) dijalankan lokal di Linux x86_64. Windows dan
  macOS divalidasi dengan 1.92.0 lewat job CI MSRV (tabel di atas); toolchain
  < 1.92 tidak diuji di sana.
* Arsitektur yang diuji hanya yang dipakai runner: Linux x86_64, Windows x86_64
  (MSVC), macOS arm64. Target lain (Linux arm64, Windows arm64, macOS x86_64,
  WebView di distro lain) tidak divalidasi.
* Job MSRV tidak menjalankan E2E (desktop/Chromium) dan clippy; keduanya hanya
  di toolchain stable.
* Hasil berlaku untuk versi dependensi di `Cargo.lock`. Pengguna yang me-resolve
  ulang bisa mendapat versi dependensi lebih baru dengan `rust-version` lebih
  tinggi; resolver Cargo ≥ 1.84 memilih versi yang cocok dengan `rust-version`
  bila field itu dideklarasikan.
* 1.91 ditolak oleh pemeriksaan `rust-version` Cargo, bukan karena error
  kompilasi; tidak ada uji `--ignore-rust-version`.

## Konsekuensi

* Publish (masih butuh persetujuan terpisah) akan mengunggah enam crate.
* Pengguna dengan toolchain < 1.92 mendapat error `rust-version` yang jelas dari
  Cargo untuk crate Transcendence, bukan error dari dependensi gtk-rs.
* Menaikkan MSRV adalah perubahan yang butuh ADR baru dan catatan CHANGELOG.
* Identifier internal `nusa` lain (dulu butir ketiga D11) **tidak** termasuk
  keputusan ini dan tetap terbuka.
