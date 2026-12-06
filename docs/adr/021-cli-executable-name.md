# ADR-021: Nama executable CLI `transcendence`

Status: **Accepted** (keputusan D9 pemilik proyek; diimplementasikan di Fase 5A,
2026-12-06). Menggantikan butir 5 ADR-018 untuk nama binary.

## Konteks

ADR-018 mengganti nama package ke `transcendence*` tetapi mempertahankan binary
CLI `nusa` sambil menunggu keputusan pemilik (D9).

## Keputusan

1. Executable CLI bernama **`transcendence`** (target `[[bin]]` satu-satunya di
   package `transcendence-cli`).
2. `nusa` **tidak** dipertahankan sebagai executable utama maupun alias.
3. Flag `--nusa-path` menjadi `--transcendence-path`. Flag lama ditolak dengan
   kode keluar 2 dan saran flag baru.
4. Teks bantuan, saran error, prefix log CLI (`[transcendence dev]`), template,
   skrip, CI, dan dokumentasi memakai `transcendence`.
5. *Legacy compatibility identifiers* tetap: `window.nusa`, `nusa.js`,
   variabel `NUSA_*` (termasuk `NUSA_PATH`), dan prefix error `[nusa:*]`.
   Runtime API, protokol IPC, dan identifier storage tidak berubah.

## Konsekuensi

* **[breaking]** Skrip yang memanggil `nusa` atau memakai `--nusa-path` harus
  diganti (docs/migration.md).
* `cargo install transcendence-cli` (setelah publish) memasang binary
  `transcendence`. Pemasangan lama `~/.cargo/bin/nusa` tidak dihapus otomatis.
* Identifier internal yang belum diganti dan bukan API yang dijanjikan:
  `/__nusa/version`, `<nusa-blocked>`, prefix log `[nusa]`, thread `nusa-timer`,
  pesan panic `Nusa:`.
