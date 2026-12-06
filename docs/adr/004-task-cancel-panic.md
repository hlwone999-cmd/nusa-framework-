# ADR-004: Pembatalan task dan kebijakan panic

Status: **Accepted**

* `spawn` mengembalikan `TaskHandle` dengan `abort()`, `status()`, `is_finished()`.
  Status: `Pending`, `Completed`, `Aborted`, `Panicked`.
* `abort()` membuang future pada kesempatan berikutnya; future tidak dipoll lagi.
* Satu task hanya ada sekali di antrian siap (wake dideduplikasi).
* Panic di dalam task ditangkap (`catch_unwind`) di target yang mendukung unwinding,
  task ditandai `Panicked`, diagnostik dilaporkan, executor tetap berjalan. Di target
  `panic = "abort"` (umumnya wasm32) panic menghentikan program seperti biasa.
* `oneshot::Receiver` menghasilkan `Err(Canceled)` bila `Sender` di-drop tanpa mengirim.
* `task::shutdown()` membatalkan semua task; dipanggil saat aplikasi di-dispose/ditutup.

## Tambahan Fase 1 (ADR-011)
* `spawn` dan `interval` mendaftar ke owner yang aktif (runtime, komponen, atau effect).
  Dispose owner membatalkan task (status `Aborted`) dan interval-nya: unmount komponen
  dan `Runtime::dispose`/`Drop` kini memutus pekerjaan asinkron miliknya.
* Task di-poll di dalam owner-nya; task yang dibuat dari task tersebut ikut menjadi milik
  owner yang sama.

## Pembatalan sampai ke thread pekerja (perbaikan review R2)
* `task::CancelToken` (`Send + Sync`): `cancel`, `is_canceled`, `wait_timeout`, dan
  `drop_guard()` → `CancelGuard` yang membatalkan token saat di-drop (`disarm` bila
  selesai normal). Future memegang guard, pekerja memegang salinan token. `abort`,
  unmount, dan `Runtime::dispose` membuang future, sehingga token ikut batal.
* Native `sleep`: pekerja menunggu di `Condvar` dan keluar seketika saat dibatalkan.
* Native `fetch`: token diperiksa sebelum koneksi, setelah header, dan di antara
  potongan body 8 KiB. Koneksi + menunggu header di `ureq` tidak bisa diinterupsi
  (best-effort, batas waktu 30 dtk; known issue C15).
* Pekerja tidak mengirim hasil bila token batal atau penerima sudah di-drop;
  `oneshot::Sender::send` juga membuang nilai dalam keadaan itu tanpa membangunkan
  executor.
* Web: `sleep` memakai `setTimeout` (tidak ada thread); `fetch` belum memakai
  `AbortController` (C16).
