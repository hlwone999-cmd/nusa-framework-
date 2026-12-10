# Panduan Berkontribusi

Terima kasih mau berkontribusi di Transcendence Framework. Halaman ini
merangkum cara menyiapkan lingkungan, aturan gaya kode, dan alur PR. Untuk
laporan kerentanan, **jangan** buka issue publik — lihat
[SECURITY.md](SECURITY.md).

## Menyiapkan lingkungan

Prasyarat:

- **Rust** dengan MSRV **1.92** (dijaga job CI "MSRV"; `rust-version` di
  `Cargo.toml`). Toolchain stable terbaru juga dipakai CI dengan
  `RUSTFLAGS=-D warnings`, jadi kode baru harus bebas warning di keduanya.
- Target **wasm32-unknown-unknown** (`rustup target add wasm32-unknown-unknown`)
  dan **wasm-bindgen-cli 0.2.130** (versi dipatok; dipakai `build web`).
- **Linux desktop**: `sudo apt-get install libwebkit2gtk-4.1-dev libgtk-3-dev
  libsoup-3.0-dev libxdo-dev` (untuk build/tes `transcendence-native`).
- **Node.js 22** + Playwright Chromium hanya untuk e2e
  (`tests/e2e/package.json`).

Catatan repo: objek git memakai format **SHA-256**; `git clone` modern
mendukungnya otomatis, tetapi `actions/checkout` tidak — itulah sebabnya CI
melakukan checkout manual (lihat `docs/known-issues.md` T2).

Verifikasi cepat:

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets
cargo test --workspace
cargo deny check            # rantai pasok (deny.toml)
node tests/e2e/phase1-security.mjs   # e2e keamanan (butuh Chromium)
node tests/e2e/phase2-resources.mjs
```

## Struktur repo

| Path | Isi |
|---|---|
| `crates/transcendence-core` | Sinyal reaktif, VDOM, diffing, router, SSR, `nusa.js` |
| `crates/transcendence-macros` | Macro `view!` |
| `crates/transcendence-web` | Renderer web (wasm-bindgen/web-sys) |
| `crates/transcendence-native` | Renderer desktop (tao/wry) |
| `crates/transcendence` | Crate pengguna (prelude, seleksi renderer per target) |
| `crates/transcendence-cli` | CLI `transcendence` (new/dev/build/serve/test/doctor/licenses) |
| `docs/` | Dokumentasi + `docs/adr/` (keputusan arsitektur) |
| `tests/e2e/` | E2E Chromium (Node) dan desktop |

## Gaya kode dan konvensi

- `cargo fmt` wajib lulus; `clippy --workspace --all-targets` wajib bersih
  (CI menjalankan keduanya dengan `-D warnings`).
- Nol `unsafe`. Hindari `unwrap()`/`expect()` di kode non-tes; error diembali-
  kan sebagai `Result`/enum error yang jelas (lihat pola `http::Error`,
  `DeviceError`, `StorageError`).
- Protokol wire antara Rust dan `nusa.js` adalah kontrak: mengubahnya berarti
  mengubah kedua sisi sekaligus dan memperbarui `docs/adr/014-ipc-validation.md`.
- Versi keenam crate lockstep (`=0.1.0` di workspace); jangan mengubah versi
  satu crate saja.
- Pesan commit ditulis dalam bahasa Indonesia, menjelaskan **mengapa** (bukan
  hanya apa); satu tema per commit/PR.

## Alur PR

1. Buat branch dari `main` dengan nama topik, mis. `phase2/css-csp-remediation`.
2. Pastikan daftar verifikasi cepat di atas hijau di lokal.
3. Buka PR dengan deskripsi: masalah, pendekatan, dan cara diverifikasi
   (tes/e2e yang ditambahkan). CI akan menjalankan 10 job.
4. Keputusan arsitektur/kebijakan baru ditulis sebagai ADR baru di
   `docs/adr/` mengikuti format ADR terakhir (Konteks → Keputusan →
   Konsekuensi); keputusan owner dicatat di status ADR.

## Dokumentasi dan bahasa

Dokumentasi, komentar, pesan CLI, dan commit memakai **bahasa Indonesia**
(kebijakan: ADR-025). Deskripsi crate di Cargo.toml dwibahasa (Indonesia +
Inggris) agar dapat ditemukan di crates.io. Jika menambah berkas dokumentasi
baru, ikuti gaya berkas di `docs/` yang ada.

## Lisensi

Kontribusi dilisensikan di bawah lisensi proyek (**MIT OR Apache-2.0**;
lihat `LICENSE-MIT`/`LICENSE-APACHE` dan ADR-020). Dengan mengirim PR, Anda
menyatakan setuju dengan hal itu.
