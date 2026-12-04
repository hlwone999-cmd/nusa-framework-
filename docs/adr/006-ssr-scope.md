# ADR-006: Cakupan SSR 1.0

Status: **Accepted**

* 1.0 hanya menyediakan **static HTML rendering** (`render_to_string`, `render_page`).
  Tidak ada hydration, state transfer, atau server adapter.
* Teks dan nilai atribut selalu di-escape. Nama tag/atribut divalidasi; atribut event
  (`on*`) dan URL `javascript:` pada atribut URL ditolak, baik di SSR maupun di jalur DOM.
* `render_to_string` melewati node yang ditolak dan melaporkan diagnostik;
  `try_render_to_string` mengembalikan error pada pelanggaran pertama.
* Tidak ada API HTML mentah. CSS yang dikirim lewat `Config::css`/`render_page` dianggap
  kode aplikasi tepercaya; urutan `</style` di-escape agar tidak menutup tag style.

## Implementasi (P0)

* `nusa_core::policy` — `check_tag`, `check_attr`, `Violation`. Juga menolak tag
  `script`, atribut `srcdoc`, serta skema `vbscript:` dan `data:text/html`. Spasi dan
  karakter kontrol dibuang sebelum skema dicek (`java\tscript:` tetap ditolak).
* Jalur DOM: `Runtime` menyaring setiap elemen sebelum create/diff; elemen ditolak
  diganti `<nusa-blocked>` tanpa anak. Interpreter JS punya lapis pengaman kedua.
* Diagnostik dilaporkan sekali per pesan (`diag::warn_once`).
* Uji regresi: `tests.rs::policy_p0`. Benchmark tidak berubah (lihat docs/benchmark.md).
