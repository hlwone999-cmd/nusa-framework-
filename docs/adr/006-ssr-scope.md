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

## Pembaruan (2026-12-08, remediasi Phase 1)

Kebijakan diperluas (masih ADR-019 D3: arah allowlist bertahap). Teks di atas
dipertahankan sebagai histori; yang berlaku kini juga menolak:

* tag animasi SVG `animate`/`set`/`animateTransform`/`animateMotion`/`discard` (SF-01);
* tag `base` (SF-03) dan atribut `http-equiv` (SF-04);
* `data:` non-gambar (SVG/XHTML/XML) pada atribut URL; gambar raster tetap diizinkan (SF-02);
* `action`/`formaction` absolut atau protocol-relative — hanya URL relatif (SF-05).

Jalur DOM membuat elemen di dalam `<svg>` dengan namespace SVG (`createElementNS`),
bukan XHTML (SF-12). Uji: `tests_phase5_p0` (Rust, policy/SSR/DOM/paritas) dan
`tests/e2e/phase1-security.mjs` (Chromium).

## Pembaruan (2026-12-09, remediasi Phase 2 / SF-06)

Resource eksternal kini **default-deny** dan CSS divalidasi dengan tokenizer
(ADR-024). `TrustedCss`/`Config.css` tetap tidak di-escape, tetapi URL/resource di
dalamnya harus same-origin, data gambar raster, atau origin yang didaftarkan
eksplisit. CSP default-deny dipasang untuk native/web; SSR memakai header host.
`'unsafe-inline'`/`'unsafe-eval'` masih sementara sampai SF-07/D15-c.
