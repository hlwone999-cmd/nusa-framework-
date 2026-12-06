# ADR-018: Distribusi crates.io dan nama package Transcendence

Status: **Accepted** (keputusan D1 pemilik proyek; diimplementasikan di Fase 5A, 2026-12-06).
Publikasi sungguhan **belum** disetujui.

## Konteks

Audit Fase 5 menemukan:
* `cargo publish --dry-run` gagal karena dependensi path tanpa `version`;
* template `transcendence new` jatuh ke `nusa = "0.1"`, yang di crates.io adalah crate
  milik proyek lain (`nusa` 0.1.9, SoundRabbit/Kagura): proyek pengguna bisa
  diam-diam memakai kode asing;
* nama produk berubah dari Nusa menjadi **Transcendence Framework**.

## Keputusan

1. Distribusi lewat crates.io dengan nama baru: `transcendence`,
   `transcendence-core`, `transcendence-macros`, `transcendence-web`,
   `transcendence-native`, dan `transcendence-cli`. Folder `crates/` mengikuti
   nama package.
2. Aplikasi hanya bergantung pada `transcendence`. Crate lain adalah crate
   implementasi yang ikut dipublikasikan karena aturan crates.io.
3. Dependensi internal dipatok `=versi` (rilis lockstep).
4. Template CLI bergantung pada `transcendence = "<versi CLI>"` bila repo lokal
   tidak ditemukan. Tidak ada jalur ke crate `nusa`. Repo lokal dikenali dari
   `crates/transcendence/Cargo.toml` dengan package `transcendence`; checkout
   lama ditolak dengan saran.
5. ~~Binary CLI tetap `nusa`.~~ **Superseded oleh ADR-021**: executable bernama `transcendence`. Identifier runtime (`window.nusa`, `nusa.js`,
   `NUSA_*`, prefix `[nusa:*]`) tidak diganti di 5A karena itu perubahan
   API/protokol. Penggantiannya butuh keputusan pemilik terpisah.
6. Nama repository GitHub tidak diganti.

## Konsekuensi

* **[breaking]** Kode pengguna mengganti `nusa::` menjadi `transcendence::` dan
  dependensinya (lihat docs/migration.md).
* Rilis berikutnya harus menaikkan versi semua crate bersamaan.
* Selama crate belum dipublikasikan, `transcendence new` tanpa repo lokal menghasilkan
  proyek yang gagal build dengan "no matching package named `transcendence`".
  CLI memperingatkan hal ini saat membuat proyek.
* Nama crates.io yang tersedia hari ini belum dicadangkan dan bisa diambil
  pihak lain sebelum publish.
