# Rantai pasok (Fase 5A)

Pemeriksaan dependensi pihak ketiga. Kebijakan ada di [`deny.toml`](../deny.toml);
workflow CI [`supply-chain.yml`](../.github/workflows/supply-chain.yml) berjalan
pada push, pull request, setiap Senin 03:17 UTC, dan manual.

| Alat | Versi (dipatok di CI) | Memeriksa |
|---|---|---|
| `cargo deny check` | 0.22.3 | advisories RustSec + crate yanked, lisensi, duplikasi/wildcard, sumber registry/git |
| `cargo audit` | 0.23.0 | advisories RustSec terhadap `Cargo.lock` |

Menjalankan lokal:

```sh
cargo install cargo-deny --version 0.22.3 --locked
cargo install cargo-audit --version 0.23.0 --locked
cargo deny check
cargo audit
```

## Hasil pertama (2026-12-06, `main` 47ea440)

* `cargo audit`: 1617 advisory dimuat, 326 crate di `Cargo.lock`: **0 kerentanan, 0
  peringatan** (unmaintained/yanked/unsound).
* `cargo deny check`: `advisories ok, bans ok, licenses ok, sources ok`;
  14 peringatan versi ganda (`syn` 2/3, `thiserror` 1/2, `system-deps` 7/9,
  `windows-sys` ×4, `windows-targets` dan turunannya, `windows-link`). Versi ganda
  hanya peringatan; semuanya dari graf `tao`/`wry`/`notify` dan tidak bisa
  dihilangkan tanpa mengubah dependensi langsung.
* Uji negatif: menghapus `MPL-2.0` dari daftar izin membuat 5 crate ditolak dan
  `cargo deny check licenses` gagal (kode 4).

## Keputusan lisensi pemilik (2026-12-06)

Setelah keputusan, `cargo deny check` tetap `advisories ok, bans ok, licenses ok,
sources ok` (14 peringatan versi ganda yang sama) dan `cargo audit` 0 kerentanan.
Uji negatif ulang (`deny.toml` diubah sementara, lalu dikembalikan):

| Perubahan | Hasil `cargo deny check licenses` |
|---|---|
| hapus `MPL-2.0` | gagal (kode 4), 5 `error[rejected]` |
| hapus `CDLA-Permissive-2.0` | gagal (kode 4), 1 `error[rejected]` (`webpki-roots`) |
| hapus `BSL-1.0` | gagal (kode 4), 1 `error[rejected]` (`xxhash-rust`) |
| tambah `GPL-3.0` yang tidak dipakai | gagal (kode 4), `error[license-not-encountered]` |

## Kebijakan

* **Kerentanan dan crate yanked** gagal. Pengecualian (`[advisories] ignore`)
  butuh alasan tertulis di file ini dan persetujuan pemilik.
* **Lisensi**: daftar izin = lisensi yang ada di graf per 2026-12-06; `MPL-2.0`,
  `CDLA-Permissive-2.0`, dan `BSL-1.0` disetujui eksplisit oleh pemilik
  (2026-12-06). Dependensi baru dengan lisensi lain membuat CI gagal sampai
  diputuskan. `unused-allowed-license = "deny"`: lisensi di daftar yang tidak
  lagi dipakai graf juga membuat CI gagal, sehingga daftar tidak bisa melebar
  diam-diam (menambah lisensi butuh dependensi yang memakainya dan keputusan).
* **Versi ganda** tetap peringatan, **wildcard** ditolak, **advisories** dan
  **yanked** gagal (tidak diubah oleh keputusan lisensi).
* **Sumber**: hanya crates.io; dependensi git ditolak.
* Contoh dan fixture `publish = false` dilewati pemeriksaan lisensi.

### Lisensi yang disetujui pemilik dan kewajibannya

Ringkasan kewajiban dari teks lisensi resmi (yang berlaku adalah teks
lisensinya, bukan ringkasan ini). Repo dan paket `.crate` Transcendence **tidak**
menyalin (vendor) kode dependensi; Cargo mengunduhnya dari crates.io beserta
file lisensi dan notice aslinya. Atribusi dan notice pihak ketiga **tidak boleh
dihapus** atau diubah bila kode tersebut disalin atau dimodifikasi.

| Lisensi | Crate | Masuk ke | Kewajiban |
|---|---|---|---|
| MPL-2.0 | `option-ext`; `cssparser`, `selectors`, `dtoa-short`, `cssparser-macros` (proc-macro, hanya saat build) | **Desktop Linux/macOS** (build default): hanya `option-ext`, lewat `transcendence-native` → `wry` → `dirs` → `dirs-sys`; tidak ada di Windows. `cssparser`, `selectors`, `dtoa-short` hanya masuk di **Android** (`wry` → `dom_query`, dependensi khusus `target_os = "android"`; Android masih eksperimental, ADR-019). `cargo deny` memeriksa semua target, jadi kelimanya tetap terlihat di sana | Copyleft **per file**, tidak menular ke kode Transcendence atau aplikasi (Larger Work, §3.3). Mendistribusikan **source** file ber-MPL (termasuk modifikasinya) harus di bawah MPL-2.0 dan memberi tahu penerima (§3.1). Mendistribusikan **executable** yang memuatnya (aplikasi desktop buatan pengguna) wajib membuat Source Code Form file MPL tersedia dan memberi tahu penerima cara memperolehnya, dengan biaya tidak melebihi biaya distribusi (§3.2). Cara pemenuhannya untuk artefak Transcendence (mis. merujuk crate dan versinya di crates.io) belum diputuskan; lihat proposal TD-37. Notice lisensi, hak cipta, dan disclaimer di source tidak boleh dihapus atau diubah (§3.4). |
| CDLA-Permissive-2.0 | `webpki-roots` (data sertifikat root) | `transcendence-native` → `transcendence` (desktop, lewat `ureq`) | Lisensi data permisif. Pihak yang membagikan (Share) data tersebut, termasuk di dalam executable, wajib menyertakan teks perjanjian atau tautannya (https://cdla.dev/permissive-2-0). Hasil (Results) pemakaian data tidak dibatasi. Tanpa jaminan. |
| BSL-1.0 | `xxhash-rust` | `transcendence-cli` (lewat `notify`, di Linux/Windows/macOS) | Boost, permisif. Notice hak cipta dan teks lisensi wajib ikut di semua salinan source (utuh atau sebagian) dan karya turunannya; **tidak** wajib untuk salinan yang hanya berupa kode objek hasil compiler (mis. executable CLI rilis). |

Dampak pada artefak Transcendence saat ini:

* **Paket `.crate`**: hanya kode Transcendence; tidak memuat kode ketiga lisensi.
* **Arsip CLI rilis** (`scripts/package-cli.sh`): memuat `xxhash-rust` sebagai kode
  objek (BSL-1.0: tanpa kewajiban notice) dan **tidak** memuat crate MPL-2.0 atau
  CDLA-Permissive-2.0 (`transcendence-cli` tidak bergantung pada
  `transcendence-native`).
* **Aplikasi desktop pengguna**: memuat `option-ext` (MPL-2.0; Linux dan macOS) dan data CDLA-Permissive-2.0 (`webpki-roots`, ketiga OS);
  kewajiban §3.2 MPL dan pemberitahuan CDLA berlaku bagi pendistribusi aplikasi.
  Belum ada alat yang membuat berkas notice pihak ketiga otomatis (lihat
  "Belum dikerjakan").

Tidak ada lisensi GPL/LGPL/AGPL di graf.

## Notice pihak ketiga (TD-37, Tahap 0–4; ADR-023)

Keputusan pemilik 2026-12-07: K2 (WebView2) disetujui dengan verifikasi, K3
(MPL-2.0), K4 (CDLA), K6 (perintah opsional), K7 (release gate) disetujui, K5
(cargo-about) disetujui dengan tes. **K1 (objc2 / Apple SDK) belum
terselesaikan.**

* `transcendence licenses` membuat notice per paket + target
  ([docs/cli.md](cli.md)); arsip CLI Linux/Windows memuat
  `THIRD-PARTY-LICENSES.md` ([docs/release.md](release.md)).
* Kebijakan: `crates/transcendence-cli/licenses/about.toml`; teks hulu yang
  dipatok + sumber + checksum: `crates/transcendence-cli/licenses/`.
* Temuan spike: cargo-about 0.9.3 `--fail` **tidak** gagal pada checksum
  klarifikasi yang salah (hanya WARN, teks generik, kode 0). CLI melakukan
  validasinya sendiri. Selain 15 crate audit, berkas lisensi windows-rs
  (`license-mit`), `dpi` (`LICENSE-LIBM-MIT`) dan `dunce` (CC0) tidak dikenali
  cargo-about dan kini diklarifikasi dengan checksum.
* **macOS:** notice target Apple ditolak; arsip CLI macOS tidak dibuat dan
  artefak macOS apa pun ditolak verifikasi rilis. Build/tes macOS di CI tetap
  berjalan.

## Belum dikerjakan

* TD-37 K1: lisensi crate objc2 dan redistribusi kode turunan Apple SDK.
* Temuan audit TD-37 (2026-12-06, fakta; interpretasi kewajiban menunggu keputusan pemilik):
  * Graf yang dikompilasi ke executable (`cargo tree -e normal` per target, contoh
    `showcase`): desktop Linux 143 crate pihak ketiga, Windows 97, macOS 94; web
    (wasm32) 18; CLI Linux 25, Windows 23, macOS 28. Lisensi selain MIT/Apache-2.0:
    Unicode-3.0 (ICU4X, `unicode-ident`), ISC (`ring`, `rustls-webpki`, `untrusted`,
    `inotify`), BSD-3-Clause (`subtle`), CC0-1.0 (`notify`), Zlib dan Unlicense
    (pilihan dalam ekspresi OR), MPL-2.0, CDLA-Permissive-2.0, BSL-1.0.
  * 15 crate tidak membawa berkas lisensi di paketnya (`objc2*`, `block2`,
    `dispatch2`, `dlopen2*`, `webview2-com*`), sehingga teks dan nama pemegang hak
    ciptanya harus diambil dari repo hulu.
  * Di Windows MSVC, `webview2-com-sys` (berlabel MIT) me-link statis
    `WebView2LoaderStatic.lib` milik Microsoft (WebView2 SDK) ke dalam executable;
    target GNU memakai `WebView2Loader.dll` yang harus ikut didistribusikan. Lisensi
    biner Microsoft ini tidak tercakup label `MIT` crate tersebut.
  * Library sistem yang di-link dinamis (WebKitGTK/GTK di Linux, WebView2 runtime,
    WKWebView) tidak ikut di artefak Transcendence; menjadi relevan bila pendistribusi
    membundelnya (mis. AppImage).
