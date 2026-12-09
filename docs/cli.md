# CLI `transcendence`

Sejak Fase 5A (D9, ADR-021) executable CLI bernama `transcendence`; nama lama
`nusa` tidak lagi dipasang, juga tidak sebagai alias.

Pasang dari repo: `cargo install --path crates/transcendence-cli`. Keputusan desain ada di
[ADR-017](adr/017-dx-tooling.md).

```
transcendence <perintah> [opsi]        transcendence --help        transcendence --version
```

Semua perintah dijalankan dari folder proyek (yang berisi `Cargo.toml`). Di root
workspace, pilih paket dengan `-p <paket>`.

## Kode keluar

| Kode | Arti |
|---|---|
| 0 | berhasil |
| 1 | perintah gagal (build gagal, prasyarat tidak ada, `doctor` menemukan kegagalan) |
| 2 | pemakaian salah: perintah/flag tak dikenal, flag tanpa nilai, nilai tidak valid, argumen berlebih |
| 130 | dihentikan dengan Ctrl+C (`transcendence dev`) |

Bila pembaca output menutup pipe lebih dulu (mis. `transcendence info | head -1`),
sisa output dibuang tanpa pesan dan kode keluar tetap milik perintahnya (T11). Hanya
`BrokenPipe` yang diperlakukan begitu: error tulis lain (mis. `transcendence info > /dev/full`,
disk penuh) dilaporkan sekali ke stderr sebagai `error: gagal menulis ke stdout: ...` dan
perintah yang seharusnya berhasil keluar dengan kode 1. Kode error perintah (1, 2) tidak
diubah. `transcendence dev` tidak berhenti karena error output; Ctrl+C tetap 130.

Error dicetak ke stderr sebagai `error: ...`, diikuti `saran: ...` bila ada langkah
perbaikan:

```
$ transcendence biuld web
error: perintah tidak dikenal: biuld
  saran: maksud Anda `transcendence build`?
```

## Perintah

### `transcendence new <nama> [--transcendence-path <dir>]`

Membuat proyek baru di folder `<nama>`:

| File | Isi |
|---|---|
| `Cargo.toml` | dependensi `transcendence` dan `[workspace]` kosong, agar proyek berdiri sendiri walau dibuat di dalam workspace lain |
| `src/main.rs` | fungsi `app()` dengan `view!`, `main` yang menjalankannya, dan tes `TestApp` |
| `README.md` | ringkasan perintah |
| `.gitignore` | |

Aturan nama: 1–64 karakter, `[A-Za-z0-9_-]`, diawali huruf, dan bukan nama yang
dicadangkan (kata kunci Rust, `std`, `con`, `nul`, ...).

Proyek baru bergantung pada crate `transcendence`. Asalnya diperiksa berurutan:

1. `--transcendence-path <repo>`;
2. variabel `NUSA_PATH`;
3. repo tempat CLI dibangun, bila masih ada;
4. `transcendence = "<versi CLI>"` dari crates.io (mis. `"0.1.0"`), dengan catatan
   bahwa build gagal bila crate itu belum tersedia di crates.io.

Path yang diberikan harus berisi `crates/transcendence/Cargo.toml` dengan package
`transcendence`. Checkout lama (sebelum Fase 5A, `crates/nusa`) ditolak dengan
saran `git pull`. Template **tidak pernah** memakai crate `nusa` di crates.io
(milik proyek lain). Nama proyek juga tidak boleh sama dengan package framework
(`transcendence`, `transcendence-core`, ...).

### `transcendence run [-p <paket>] [--release]`

Menjalankan `cargo run` (aplikasi desktop).

### `transcendence build <web|desktop> [-p <paket>] [--release]`

* `web`:
  1. memeriksa prasyarat lebih dulu:
     * target `wasm32-unknown-unknown` terpasang;
     * versi `wasm-bindgen` CLI **sama persis** dengan crate `wasm-bindgen` di `Cargo.lock`.

     Bila ada yang tidak cocok, CLI mencetak perintah perbaikan yang tepat, mis. `cargo install wasm-bindgen-cli --version 0.2.130 --locked`.
  2. menjalankan `cargo build --target wasm32-unknown-unknown`;
  3. menjalankan `wasm-bindgen`;
  4. menulis `dist/` (`index.html`, `app.js`, `app_bg.wasm`).
* `desktop`: `cargo build`.
* `android`, `ios`: belum didukung (experimental, ADR-007). Perintah ini gagal dengan kode 1, menyebut prasyaratnya, dan menyarankan `transcendence doctor`.

### `transcendence serve [dir] [--port <port>] [--allow-origin <origin[,origin]>]`

Menyajikan `dir` (bawaan `dist/`) di `http://localhost:8080`, khusus untuk
pengembangan. Server hanya mendengarkan `127.0.0.1`. Respons HTML memakai CSP
default-deny; `--allow-origin` (dipisah koma) menambahkan origin eksplisit untuk
CSP dev server. Nilai ini harus sama dengan allowlist aplikasi.

* **Path confinement.** Path di luar folder ditolak, termasuk `..` yang di-encode dan symlink ke luar. File tersembunyi (`.env`) juga ditolak.
* **Header.** Respons memakai `X-Content-Type-Options: nosniff` dan `Cache-Control: no-store`.
* **MIME.** html, js/mjs, css, wasm, json, svg, png, jpg, gif, webp, avif, ico, font (woff, woff2, ttf, otf), txt, map, webmanifest, xml, audio/video umum, dan pdf. Ekstensi lain disajikan sebagai `application/octet-stream`.

### `transcendence dev [desktop|web] [-p <paket>] [--port <port>] [--poll] [--allow-origin <origin[,origin]>]`

Build ulang otomatis saat file berubah.

* **Desktop** (bawaan): build, jalankan, lalu ganti proses lama setelah build berikutnya berhasil. Bila build gagal, aplikasi lama tetap berjalan. Ctrl+C, SIGTERM, dan SIGHUP menghentikan aplikasi anak sebelum CLI keluar (kode 130).
* **Web**: build web, lalu sajikan `dist/` dengan skrip muat ulang. Halaman dimuat ulang setelah build berikutnya berhasil.

Pengawasan file:

* Memakai notifikasi filesystem (inotify, FSEvents, ReadDirectoryChangesW). Bila tidak tersedia, CLI kembali ke polling tiap 500 ms dan mencetak alasannya.
* `--poll` memaksa polling, mis. untuk folder jaringan, bind mount Docker, atau WSL ke drive Windows.
* Yang memicu build: `*.rs`, `*.toml`, `*.css`, `*.html`, `*.js`.
* Yang diabaikan: `target/`, `dist/`, `node_modules/`, dan path tersembunyi.
* Perubahan beruntun dalam 200 ms digabung.

State di memori hilang saat aplikasi dimuat ulang (known issue T1).

### `transcendence test [-p <paket>] [--release] [-- <arg cargo test>]`

Menjalankan `cargo test`. Argumen setelah `--` diteruskan ke biner tes, mis.
`transcendence test -- --nocapture`. Tes `TestApp` berjalan tanpa browser maupun webview;
lihat [testing.md](testing.md).

### `transcendence doctor`

Memeriksa toolchain dan dependensi platform, lalu mencetak saran untuk setiap masalah.

| Kelompok | Pemeriksaan | Bila tidak ada |
|---|---|---|
| Rust | `rustc`, `cargo` | gagal |
| Web | target `wasm32-unknown-unknown`; `wasm-bindgen` CLI = versi di `Cargo.lock` | gagal |
| Desktop Linux | `webkit2gtk-4.1`, `gtk+-3.0`, `libsoup-3.0` (pkg-config) | gagal |
| Desktop Linux | `xdg-open` (untuk `device::open_url`) | peringatan |
| Desktop Windows | WebView2 Runtime | gagal |
| Desktop macOS | Xcode / Command Line Tools | gagal |
| Android (experimental) | `ANDROID_HOME`, `ANDROID_NDK_HOME`, target `aarch64-linux-android` | peringatan |
| iOS (experimental, macOS) | target `aarch64-apple-ios` | peringatan |

Kode keluar 1 bila ada pemeriksaan yang gagal. Peringatan tidak memengaruhi kode
keluar. Kelompok "Lisensi (opsional)" memeriksa `cargo-about` 0.9.3 untuk
`transcendence licenses`; bila tidak ada hanya peringatan.

### `transcendence licenses [-p <paket>] [--target <triple>] [--output <file>] [--config <about.toml>] [--no-install]`

Membuat notice lisensi pihak ketiga (Markdown) untuk satu paket dan satu target
build (TD-37, ADR-023). Opsional: `build` tidak berubah dan tidak membuat notice.

```sh
transcendence licenses --target x86_64-unknown-linux-gnu --output THIRD-PARTY-LICENSES.md
transcendence licenses --target wasm32-unknown-unknown --output dist/THIRD-PARTY-LICENSES.md
```

* `--target`: default host. Didukung: `x86_64-unknown-linux-gnu`,
  `x86_64-pc-windows-msvc`, `wasm32-unknown-unknown`. **Target Apple ditolak**
  (TD-37 K1, lisensi objc2 belum terverifikasi); target lain ditolak sebagai belum
  diaudit.
* Isi: tabel komponen yang di-link (`cargo tree -e normal,no-proc-macro`), teks
  lisensi lengkap dari berkas hulu, Source Code Form MPL-2.0 (URL crates.io +
  SHA-256 Cargo.lock), `LICENSE.txt`/`NOTICE.txt` Microsoft WebView2 SDK
  1.0.3800.47 (Windows MSVC), notice pustaka standar Rust dari toolchain, dan
  appendix proc-macro (tidak di-link). Tanpa waktu dan path absolut: dua kali
  jalan = hasil identik.
* Gagal (kode 1, tidak ada berkas ditulis) bila: lisensi di luar kebijakan,
  checksum klarifikasi salah, teks generik/placeholder, notice tidak lengkap,
  versi crate berbeda dari teks yang dipatok, atau biner WebView2 tidak cocok.
* Alat: `cargo-about` 0.9.3. Bila tidak ada di PATH, dipasang otomatis ke
  `$CARGO_HOME/transcendence-tools/cargo-about-0.9.3` (sekali, butuh jaringan);
  `--no-install` mematikannya. Butuh `Cargo.lock` mutakhir.
* `--config`: kebijakan cargo-about sendiri (format `about.toml`) sebagai ganti
  `crates/transcendence-cli/licenses/about.toml`; validasi tetap berlaku.
* Aplikasi Anda sendiri harus `publish = false` (bawaan template) atau punya
  field `license`.

### `transcendence info`

Menampilkan ringkasan:

* versi CLI, platform host, `rustc`, `cargo`, dan `wasm-bindgen`;
* nama paket, root workspace, dan folder target;
* versi `transcendence` dan `wasm-bindgen` di `Cargo.lock`;
* apakah `dist/` sudah dibuild.

Tidak pernah gagal.

### `transcendence clean [-p <paket>] [--all]`

Menghapus `dist/` dan hasil build paket (`cargo clean -p`), untuk host dan wasm32.
Dengan `--all`, menjalankan `cargo clean` untuk seluruh workspace.

## Konfigurasi

Tidak ada `nusa.toml` (ADR-017): nama paket, profil, dan target dibaca dari
`Cargo.toml`/`cargo metadata`.

| Variabel | Arti |
|---|---|
| `NUSA_PATH` | repo Nusa untuk `transcendence new` |
| `CARGO_TARGET_DIR` | dihormati lewat `cargo metadata` |
