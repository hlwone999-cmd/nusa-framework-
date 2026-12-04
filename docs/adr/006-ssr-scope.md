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
