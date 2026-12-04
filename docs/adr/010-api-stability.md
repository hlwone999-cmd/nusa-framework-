# ADR-010: Stabilitas API publik

Status: **Accepted**

* Setiap API publik diberi label di dokumentasi: **stable**, **experimental**, atau
  **internal** (lihat docs/api-status.md).
* Sebelum 1.0 (0.x), perubahan breaking diperbolehkan **dengan** entri CHANGELOG dan
  panduan migrasi. Setelah 1.0 mengikuti SemVer.
* Protokol wire Rust ↔ JS diberi nomor versi (`wire::PROTOCOL_VERSION`); renderer
  menolak interpreter dengan versi berbeda.
