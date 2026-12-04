# ADR-009: Konsistensi storage

Status: **Accepted**

* API sinkron key-value string. `set`/`remove` mengembalikan `Result<(), StorageError>`;
  kegagalan tidak lagi diabaikan.
* Native: satu file `storage.tsv` per `app_id`, ditulis atomik (file sementara + rename).
  Isi di memori diperbarui hanya bila penulisan berhasil.
* `app_id` divalidasi: 1–128 karakter `[A-Za-z0-9._-]`, bukan `.`/`..`, sehingga folder
  data tidak bisa keluar dari folder data platform.
* Web: `localStorage`; error kuota/akses dikembalikan sebagai `StorageError`.
* Serialisasi nilai terstruktur diserahkan ke aplikasi (mis. JSON) untuk 1.0.

## Implementasi (P0)

* `storage::set`/`remove` → `Result<(), StorageError>` (`kind`: Unavailable/Quota/Io).
  **Breaking change**; lihat docs/migration.md.
* `FileStorage` menulis atomik (tmp + rename) dan baru memperbarui memori setelah
  penulisan berhasil. Error baca file selain "tidak ada" dilaporkan lewat `diag`.
* `validate_app_id` / `Config::validate`: segmen `[A-Za-z0-9_-]` dipisah titik, 1–128
  karakter. Native keluar dengan kode 2 dan pesan diagnostik bila tidak valid; web
  mengembalikan `WebError::Config`. `Config::new` selalu menurunkan app_id yang valid.
