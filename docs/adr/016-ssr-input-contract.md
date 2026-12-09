# ADR-016: Kontrak input SSR dan halaman statis per route

Status: **Accepted** (diimplementasikan di Fase 3, 2026-12-06). Melengkapi ADR-006
(cakupan SSR: tanpa hydration/streaming).

## Konteks

SSR P0 sudah meng-*escape* teks dan atribut serta memvalidasi tag/atribut. Sisa
masalah: CSS `render_page` berupa `&str` sehingga status "tepercaya" tidak terlihat di
tipe; nilai `style` tidak diperiksa; tidak ada `<meta>`/`lang` per halaman; dan tidak
ada cara merender aplikasi untuk route tertentu tanpa mengubah route aplikasi lain.

## Keputusan

| Input | Tipe | Perlakuan |
|---|---|---|
| teks node | `Node::Text` | selalu di-escape |
| nilai atribut | `String` | di-escape; nama divalidasi; atribut event, `srcdoc`, URL berbahaya, dan `style` berbahaya ditolak (`policy`) |
| CSS halaman | `TrustedCss` | tidak di-escape; hanya `</` dinetralkan |
| HTML mentah di `<head>` | `TrustedHtml` | apa adanya; **tidak ada** jalur HTML mentah di dalam pohon node |
| judul, meta, `lang` | `&str` | di-escape; `lang` divalidasi (huruf, angka, `-`) |

* `TrustedCss::from_trusted` / `TrustedHtml::from_trusted`: nama konstruktor sengaja
  eksplisit agar mudah diaudit (`grep from_trusted`). Escaping bukan sanitasi; kedua tipe
  tidak boleh dibuat dari input pengguna.
* `policy::Violation::UnsafeStyle`: nilai `style` dinormalisasi (komentar, whitespace,
  karakter kontrol, dan backslash dibuang, huruf kecil) lalu ditolak bila memuat
  `expression(`, `javascript:`, `vbscript:`, `-moz-binding`, `behavior:`, `</`, atau
  `<!--`. Berlaku untuk SSR **dan** DOM (satu kebijakan).
* `Page::new(title).lang(..).meta(..).property(..).css(..).head(..)` dengan
  `render`/`try_render`/`render_route`. `render_page(title, css, body)` tetap ada dan
  memakai `Page`.
* `render_route(route, view)` / `try_render_route`: `view` dijalankan di `RuntimeCtx`
  baru dengan route itu, lalu semua owner, effect, dan komponennya di-dispose. Route
  runtime lain di thread yang sama tidak berubah.
* Komponen yang dirender SSR mewarisi konteks owner pemanggil (sebelumnya memakai
  konteks bawaan thread, sehingga `router::current()` di dalam komponen salah).

## Konsekuensi

* **Breaking**: atribut `style` yang memuat pola di atas kini dibuang (atau error di
  mode ketat), di DOM maupun SSR.
* Daftar pola `style` adalah *denylist* untuk vektor eksekusi skrip yang dikenal, bukan
  sanitasi CSS penuh (mis. `url()` ke domain luar tetap diizinkan).
* **Pembaruan Phase 2/ADR-024:** resource eksternal kini default-deny dan CSS
  divalidasi dengan tokenizer; `url()` ke domain luar hanya boleh untuk origin yang
  didaftarkan eksplisit. Teks di atas dipertahankan sebagai histori.
