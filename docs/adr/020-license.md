# ADR-020: Lisensi dan pemegang hak cipta

Status: **Accepted** (keputusan D10, disetujui eksplisit oleh pemilik proyek,
diimplementasikan 2026-12-06).

## Konteks

Sejak commit awal `e4404e1`, `Cargo.toml` menyatakan `MIT OR Apache-2.0`
tanpa catatan persetujuan pemilik dan tanpa file lisensi. Audit Fase 5 dan
Fase 5A menandainya sebagai penghalang publikasi.

## Keputusan

* Lisensi: **`MIT OR Apache-2.0`** (pengguna boleh memilih salah satu).
* Copyright holder: **Femas Syahrul Khusnaini**.
* Notice: `Copyright (c) 2026 Femas Syahrul Khusnaini`. Tahun 2026 adalah
  tahun pembuatan proyek (commit pertama 2026-12-04). Tahun tidak diubah tanpa
  alasan yang terdokumentasi.
* File `LICENSE-MIT` dan `LICENSE-APACHE` di akar repo dan di setiap crate
  publik. Teks Apache-2.0 tidak diubah; notice diletakkan di atasnya.
* Kontribusi yang diajukan ke proyek dilisensikan ganda dengan syarat yang
  sama, kecuali dinyatakan lain (README).

## Konsekuensi

* Field `license` di keenam crate publik konsisten lewat `license.workspace`.
* Lisensi dependensi pihak ketiga tidak berubah dan tidak dicakup ADR ini.
* Kesiapan legal penuh untuk rilis tetap bergantung pada persyaratan lain
  (persetujuan publish, pemeriksaan ulang nama crate).
