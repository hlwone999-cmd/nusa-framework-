# ADR-015: Router, bentuk route, dan riwayat lintas platform

Status: **Accepted** (diimplementasikan di Fase 3, 2026-12-06). Melengkapi ADR-011
(route per runtime) dan ADR-014 (event sistem `route`).

## Konteks

Sebelum Fase 3 (lihat [audit/baseline.md](../audit/baseline.md#pra-fase-3--2026-12-06-commit-ba0483e)):
parameter tidak di-*decode*, query tidak bisa dibaca, `/a/` dan `/a` dianggap berbeda
oleh `link`, tidak ada redirect/guard/nested/layout, dan desktop tidak punya riwayat
sama sekali karena WebKitGTK macet pada `history.pushState` di halaman `load_html` (P1).

## Keputusan

### 1. Bentuk kanonis route (`router::normalize`)

Satu fungsi, sama persis di Rust dan `nusa.js`:

* diawali `/`, `#` di depan dibuang; `/` ganda digabung, `/` di akhir dibuang
  (kecuali `/`); `?` tanpa isi dibuang;
* byte yang tidak boleh mentah di URL (kontrol, spasi, non-ASCII, `"<>\^`{|}`) di-*encode*
  `%XX`; `%XX` yang sudah ada tidak diubah. Ini yang dilakukan browser pada
  `location.hash`, sehingga route dari URL, dari `navigate()`, dan dari riwayat native
  selalu berupa string yang sama. Fungsi ini idempoten.

Route disimpan ter-*encode*. `Params::get`, `query()`, dan `Location` mengembalikan nilai
yang sudah di-*decode* (`+` di query = spasi). `url(path, &[(k, v)])` membangun query
yang di-*encode* dengan benar.

### 2. Router

`Router::{route, redirect, nest, guard, layout, fallback, view}`:

* pola dicocokkan per segmen; `:nama` dan `*` (sisa path);
* `redirect` dan guard yang menolak (`Err(tujuan)`) memakai **replace**: entri yang
  dialihkan tidak masuk riwayat, sehingga *back* tidak memantul ke redirect lagi. Query
  dibawa ke tujuan redirect bila tujuan tidak punya query sendiri;
* pengalihan dibatasi 16 langkah per render; putaran dilaporkan `diag::warn_once`
  dan fallback dirender;
* `nest(prefix, Router)` dengan pola anak relatif; parameter awalan diwariskan;
  `layout` membungkus semua halaman router itu (termasuk fallback).

### 3. Riwayat

Patch baru (protokol v3): `Patch::Navigate { path, replace }` (wire: `["nav", 0|1, path]`)
dan `Patch::Go { delta }` (wire: `["go", 0, "<delta>"]`). API: `navigate`, `replace`,
`back`, `forward`.

| Platform | Penyimpanan | `back`/`forward` |
|---|---|---|
| Web (`urlSync = true`) | `history.pushState`/`replaceState` dengan hash | `history.go`, tombol browser, URL diketik langsung (`hashchange`) |
| Native (`urlSync = false`) | stack di `nusa.js` (maks. 200 entri) | stack yang sama; mengirim event `route` |
| `TestRenderer` | stack di memori, perilaku sama dengan native | `TestApp::back/forward` |

Tidak ada jalan pintas di Rust untuk `back`: perintah dikirim ke target, dan target
mengirim balik event `route`. Dengan begitu tombol fisik/browser dan `router::back()`
melewati jalur yang sama.

## Konsekuensi

* E2E web, E2E desktop, dan `TestApp` menghasilkan urutan riwayat yang sama
  (`root → r:satu dua:a b → r:baru:- → back → forward → back → back`).
* **Breaking**: `Patch::Navigate` mendapat field `replace`; `Patch::Go` baru; versi
  protokol 3. Route dengan `/` di akhir, `/` ganda, atau karakter tak-aman kini
  dinormalisasi; `Params::get` mengembalikan nilai ter-*decode*.
* Tombol back fisik Android belum dihubungkan (P3).
