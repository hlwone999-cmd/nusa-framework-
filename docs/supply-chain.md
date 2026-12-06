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

## Kebijakan

* **Kerentanan dan crate yanked** gagal. Pengecualian (`[advisories] ignore`)
  butuh alasan tertulis di file ini dan persetujuan pemilik.
* **Lisensi**: daftar izin = lisensi yang sudah ada di graf per 2026-12-06. Ini
  mendokumentasikan keadaan, bukan keputusan lisensi baru. Dependensi baru dengan
  lisensi lain membuat CI gagal sampai diputuskan.
* **Sumber**: hanya crates.io; dependensi git ditolak.
* Contoh dan fixture `publish = false` dilewati pemeriksaan lisensi.

### Lisensi yang perlu ditinjau pemilik

| Lisensi | Crate | Catatan |
|---|---|---|
| MPL-2.0 | `cssparser`, `cssparser-macros`, `selectors`, `dtoa-short`, `option-ext` | copyleft per file: perubahan pada file crate itu sendiri wajib dibuka; tidak menular ke kode Transcendence. Semuanya ditarik `wry` (desktop, `transcendence-native`): lewat `dom_query` dan `dirs` → `dirs-sys` |
| CDLA-Permissive-2.0 | `webpki-roots` | lisensi data (sertifikat root); permisif |
| BSL-1.0 | `xxhash-rust` | Boost, permisif |

Tidak ada lisensi GPL/LGPL/AGPL di graf.
