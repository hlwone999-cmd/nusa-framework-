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
