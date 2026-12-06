# ADR-010: Stabilitas API publik

Status: **Accepted**

* Setiap API publik diberi label di dokumentasi: **stable**, **experimental**, atau
  **internal** (lihat docs/api-status.md).
* Sebelum 1.0 (0.x), perubahan breaking diperbolehkan **dengan** entri CHANGELOG dan
  panduan migrasi. Setelah 1.0 mengikuti SemVer.
* Protokol wire Rust ↔ JS diberi nomor versi (`wire::PROTOCOL_VERSION`); renderer
  menolak interpreter dengan versi berbeda.

## Implementasi (P0)

* `wire::PROTOCOL_VERSION = 1` dan `nusa.version` di interpreter; renderer web menolak
  interpreter dengan versi lain (`WebError::Interpreter`).
* `nusa.apply` tidak lagi berhenti pada patch pertama yang gagal: patch itu dilewati,
  dicatat di `console.error`, dan jumlah kegagalannya dikembalikan ke Rust (`diag::error`).

## Fase 1
* `PROTOCOL_VERSION` = 2: op `"ib"` (`Patch::InsertBefore`) ditambahkan (ADR-012).

## Fase 3
* `PROTOCOL_VERSION` = 3: op `"nav"` membawa flag *replace* di posisi id
  (`["nav", 0|1, path]`) dan op baru `"go"` (`["go", 0, "<delta>"]`) untuk
  `Patch::Go` (ADR-015). `nusa.version` = 3.
* Enum publik yang bertambah varian (`Patch::Go`, `policy::Violation::UnsafeStyle`)
  dicatat sebagai breaking: `match` yang lengkap tanpa `_` tidak lagi terkompilasi.
