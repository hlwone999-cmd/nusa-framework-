# ADR-025: Kebijakan bahasa teks pengguna (R7 / AUD-13)

Status: **Accepted** (remediasi audit eksternal 2026-12-10)

## Konteks

Seluruh teks pengguna — README, pesan error runtime, diagnostik CLI
(`transcendence doctor`, pesan `serve`, template proyek) — berbahasa Indonesia.
Framework akan menghadap audiens global di crates.io; halaman crate yang
seluruhnya berbahasa Indonesia mengejutkan pengunjung non-Indonesia (temuan
AUD-13, sev menengah). Laporan audit (resep R7) meminta keputusan bahasa
ditetapkan **sebelum** publikasi, dengan dua pilihan sah: bahasa Inggris +
terjemahan, atau dwibahasa penuh.

## Keputusan

1. **README akar dan description keenam crate dalam bahasa Inggris**, dengan
   `README.id.md` sebagai terjemahan Indonesia yang dirujuk dari README.
2. **Pesan runtime tetap bahasa Indonesia untuk rilis 0.1.0** — dianggap gaya
   proyek dan dinyatakan jujur di README ("runtime messages are Indonesian").
3. **Migrasi bertahap pesan error ke bahasa Inggris di 0.2.0** — error API
   publik (`Result::Err`) dan diagnostik CLI diutamakan sebelum pesan UI.
4. Dokumen internal (ADR, docs/) boleh tetap berbahasa Indonesia; halaman yang
   mengejutkan adalah halaman publik crates.io (README + description).

## Konsekuensi

- **Pra-publish (Langkah 0 runbook):** terjemahkan README akar ke bahasa
  Inggris, pindahkan versi Indonesia ke `README.id.md`, tulis description
  crate dalam bahasa Inggris, dan tambahkan catatan gaya pesan runtime.
- Teks publik tetap tunduk pada larangan klaim CSP di ADR-024: tidak boleh
  mengklaim "mengeksekusi tanpa `unsafe-inline`".
- R9 (audit): `#![warn(missing_docs)]` bertahap di core dan facade berjalan
  seiring migrasi EN di 0.2.0, sehingga dokumentasi API berbahasa Inggris
  sejak awal.
- Biaya dwibahasa: dua berkas README harus sinkron; `README.id.md` ditautkan
  di atas README dan diperbarui pada perubahan konten material.
