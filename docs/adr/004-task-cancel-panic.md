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
