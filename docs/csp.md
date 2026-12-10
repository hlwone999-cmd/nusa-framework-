# Resource policy dan Content Security Policy

Sejak Phase 2 (D15-b / SF-06), resource eksternal **ditolak secara default**.
Resource relatif/same-origin dan `data:` gambar raster tetap diizinkan.

## Konfigurasi aplikasi

```rust
use transcendence::prelude::*;
use transcendence_core::resource::ResourceKind;

let config = Config::new("Aplikasi")
    .allow_origin(ResourceKind::Image, "https://cdn.example.com")?
    .allow_origin(ResourceKind::Font, "https://cdn.example.com")?;
```

Origin harus eksplisit, tanpa wildcard/path/query/fragment. Allowlist bersifat
per jenis resource: origin gambar tidak otomatis mengizinkan font, CSS, frame,
media, atau koneksi.

`ResourcePolicy::allow_origin`/`with_origin` juga dapat dipakai langsung dan
dipasang ke `Config::resource_policy` atau `Page::resource_policy`.

## CSS

`style="..."`, `<style>`, dan `TrustedCss`/`Config.css` divalidasi dengan
tokenizer CSS. Yang diperiksa mencakup `@import`, `url()`, `image-set()`,
`-webkit-image-set()`, `@font-face`, escape CSS, komentar, `behavior`,
`-moz-binding`, dan `expression()`. `data:image/svg+xml`, `data:text/css`, dan
data non-gambar ditolak.

`<link rel=stylesheet>` eksternal juga harus memakai origin `Style` yang
terdaftar. `href` pada `<a>`/`<area>` adalah navigasi dan tidak terkena kebijakan
resource.

## CSP bawaan

- **Native:** `<meta http-equiv="Content-Security-Policy">` disisipkan ke halaman
  yang dihasilkan dari `Config::resource_policy`.
- **Web:** `transcendence::web::mount` menyisipkan meta CSP dari
  `Config::resource_policy`.
- **Dev server:** `transcendence serve`/`dev web` mengirim header CSP untuk
  respons HTML. Origin tambahan untuk server dev:
  `transcendence serve dist --allow-origin https://cdn.example.com`.
  Nilai ini harus konsisten dengan allowlist aplikasi.
- **SSR:** framework hanya menghasilkan HTML. Host **wajib** mengirim header:

```http
Content-Security-Policy: default-src 'none'; script-src 'self' 'unsafe-inline' 'unsafe-eval'; style-src 'self' 'unsafe-inline'; img-src 'self' data:; font-src 'self'; media-src 'self'; frame-src 'self'; connect-src 'self'; object-src 'none'; base-uri 'none'; form-action 'self'; manifest-src 'self'; frame-ancestors 'none'
```

String itu tersedia dari `ResourcePolicy::csp_header()`; gunakan `csp()` untuk
meta (tanpa `frame-ancestors`).

### Kompatibilitas sementara

`'unsafe-inline'` dan `'unsafe-eval'` masih diperlukan oleh bootstrap inline dan
`js::eval` (`new Function`). Keduanya **sementara** dan harus dihapus bersama
refactor SF-07/D15-c. Jangan menghapusnya tanpa mengganti mekanisme bootstrap/eval,
karena aplikasi native/web akan berhenti berjalan.

Sejak remediasi AUD-01, skrip muat-ulang dev server (`transcendence serve` /
`dev web`) tidak lagi disisipkan sebagai skrip inline: server menyajikannya
sebagai berkas eksternal same-origin `/__nusa/reload.js` yang diizinkan oleh
`script-src 'self'`. Halaman dev dengan itu tidak menambah kebutuhan
`'unsafe-inline'`; dua kompatibilitas di atas tetap dipertahankan sampai
refactor SF-07/D15-c.

**Wajib saat publikasi (AUD-01):** teks crates.io dan README tidak boleh
mengklaim "mengeksekusi tanpa `unsafe-inline`". Frasa yang benar: *resource
eksternal default-deny; eval kode tepercaya via `js::eval`; CSP ketat menyusul.*

### Batas platform

Verifikasi CSP saat ini: **Linux/Chromium**. WebView2 (Windows), WKWebView
(macOS/iOS), WebKitGTK selain Linux, dan Android WebView **UNVERIFIED** sampai
diuji. Meta CSP tidak mendukung `frame-ancestors`, `report-uri`, atau `sandbox`;
gunakan header HTTP untuk arahan tersebut.

## Yang tidak dicakup

- `http::get`/`http::Request` dari kode Rust adalah kode aplikasi tepercaya, bukan
  pemuatan resource browser. CSP `connect-src` hanya berlaku untuk fetch/XHR/
  WebSocket/EventSource di browser.
- `TrustedHtml` di `Page::head` adalah escape hatch eksplisit kode aplikasi.
