# ADR-024: Kebijakan resource eksternal dan CSP (D15-b / SF-06)

Status: **Accepted** (owner authorization 2026-12-09; D15-b / Phase 2)

## Konteks

SF-06 menemukan bahwa CSS `url()`, `@import`, `<style>`, `style="..."`, dan
`<link rel=stylesheet>` dapat memuat resource dari host mana pun. `is_unsafe_style`
hanya mendeteksi pola eksekusi skrip; `url()` ke domain luar tetap diizinkan
(P13/ADR-016). Tidak ada CSP bawaan untuk halaman native atau dev server.

Owner menyetujui arah berikut: default-deny resource eksternal, allowlist origin
eksplisit per aplikasi tanpa wildcard, cakupan CSS/gambar/font/iframe/media/connect,
validasi CSS dengan tokenizer, data URI hanya gambar raster, CSP untuk native dan
dev server, dokumentasi integrasi SSR, serta kompatibilitas sementara
`'unsafe-inline'`/`'unsafe-eval'`.

## Keputusan

1. **Default-deny.** URL relatif/same-origin dan `data:` gambar raster tetap
   diizinkan. Semua URL absolut eksternal harus terdaftar eksplisit.
2. **Allowlist per jenis resource.** `ResourceKind` = `Style`, `Image`, `Font`,
   `Frame`, `Media`, `Connect`. `Config::allow_origin(kind, origin)` dan
   `ResourcePolicy::allow_origin` menolak wildcard, path, query, fragment, dan
   userinfo.
3. **Validasi CSS dengan tokenizer** (`cssparser`). `@import`, `url()`,
   `image-set()`/`-webkit-image-set()`, `@font-face`, escape CSS, dan komentar
   diperiksa. `TrustedCss`/`Config.css` hanya melewati pemeriksaan breakout HTML
   (`</` sudah dinetralkan), bukan pemeriksaan resource.
4. **HTML resource-aware.** `<img src/srcset>`, `<source>`, `<video>`, `<audio>`,
   `<track>`, `<iframe>`, `<frame>`, `<embed>`, `<object>`, `<link>`, `<use>`,
   `<image>`, `<feImage>`, `<body/table background>`, `<a ping>`, dan `style`
   divalidasi sesuai jenis resource. `href` pada `<a>`/`<area>` tetap navigasi.
5. **CSP.** `ResourcePolicy::csp()` dipasang sebagai meta di halaman native dan
   halaman web; `csp_header()` dipakai dev server dan dokumentasi SSR.
   `'unsafe-inline'`/`'unsafe-eval'` adalah kompatibilitas sementara sampai
   SF-07/D15-c.
6. **Data URI.** Hanya `image/png|jpeg|jpg|gif|webp|avif|bmp|x-icon|vnd.microsoft.icon|apng`.
   SVG/CSS/font data URI ditolak.
7. **Verifikasi.** Unit test Rust, E2E Chromium (`tests/e2e/phase2-resources.mjs`),
   dan CI Linux/Chromium. WebView2/WKWebView/WebKitGTK selain Linux tetap
   **UNVERIFIED** sampai diuji.

## Konsekuensi

- **[breaking]** Resource eksternal (CSS, gambar, font, iframe, media, koneksi)
  diblokir secara default. Aplikasi harus memanggil `Config::allow_origin` atau
  `ResourcePolicy::allow_origin`.
- **[breaking]** `Config` mendapat field `resource_policy`; kode yang memakai
  struct literal `Config { .. }` perlu menyesuaikan. `Config::new` tidak berubah.
- **[breaking]** CSS dengan `url()`/`@import` eksternal ditolak; aplikasi yang
  memakai CDN harus mendaftarkan origin.
- `TrustedHtml` di `Page::head` tetap escape hatch kode aplikasi tepercaya dan
  tidak melewati CSP host/native.
- CSP ketat tanpa `'unsafe-inline'`/`'unsafe-eval'` belum kompatibel dengan
  bootstrap inline dan `js::eval`; itu pekerjaan SF-07/D15-c.
- SSR tidak mengirim header; host wajib memasang `Content-Security-Policy` dari
  `ResourcePolicy::csp_header()` (lihat `docs/csp.md`).

## Batasan lapis JS (AUD-09, remediasi 2026-12-10)

Lapis kedua JavaScript (`js/nusa.js`) menyalin kebijakan tag/atribut/URL dari
Rust, tetapi **tidak** menerapkan `ResourcePolicy` (allowlist origin).
Pencegahan resource eksternal di jalur DOM sepenuhnya bergantung pada meta CSP
yang disuntik renderer bawaan. Untuk renderer bawaan ini cukup (CSP selalu
ada), tetapi pihak ketiga yang memakai protokol patch langsung tanpa meta CSP
tidak tertahan di lapisan JS: `img src` eksternal tetap lolos pada level
`nusa.js`.

Konsekuensi bagi renderer pihak ketiga: wajib menyuntikkan meta CSP dari
`ResourcePolicy::csp()` sendiri sebelum memuat halaman. Batasan ini juga
berlaku pada skrip muat-ulang dev server yang kini eksternal
(`/__nusa/reload.js`), yang hanya diizinkan oleh `script-src 'self'`.
