# ADR-019: Keputusan pemilik Fase 5 (platform, HTML, panic)

Status: **Accepted** sebagai arah (keputusan D2–D4 pemilik proyek, 2026-12-06).
Implementasi D3 dan D4 **belum** dilakukan.

## D2 — Platform rilis awal

* Rilis awal: **Web (Chromium)** dan **Linux**.
* Berikutnya: Windows dan macOS **beta** setelah validasi runtime; Android dan
  iOS **eksperimental** sampai validasi lengkap.
* Klaim dukungan platform hanya sah dengan bukti build, instalasi, peluncuran,
  dan uji runtime. Kompilasi di CI saja tidak cukup.
* ADR-007 (matriks platform) tetap berlaku untuk kriteria; status rilis
  mengikuti D2.

## D3 — Keamanan HTML

Arah kebijakan: **allowlist** tag/atribut/URL, menggantikan blocklist.
Implementasi: Fase 5B. Sampai itu selesai, perilaku sanitasi tetap seperti
ADR-006/ADR-016.

## D4 — Panic

Arah kebijakan: **fail-fast dengan diagnostik** (aplikasi berhenti dengan
pesan yang jelas, bukan berjalan dalam keadaan rusak).
Implementasi: Fase 5C. Sampai itu selesai, perilaku panic tetap seperti hasil
audit Fase 5 (native keluar tanpa cleanup, WASM bisa menjadi zombie, `TestApp`
bisa diam-diam basi). **Belum diperbaiki.**
