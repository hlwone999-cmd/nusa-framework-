# Kebijakan Keamanan

## Versi yang didukung

Framework masih sebelum 1.0, jadi perbaikan keamanan diterapkan di `main` dan
dirilis sebagai versi baru (0.1.x, lockstep keenam crate). Tidak ada backport
ke rilis lama.

| Versi | Didukung |
|---|---|
| `main` (0.1.x unreleased) | Ya |
| rilis/tag lama | Ya, sampai versi baru terbit; lalu tinggalkan |

## Cara melaporkan kerentanan

**Jangan** buka issue publik untuk kerentanan yang bisa dieksploitasi.

1. **Kanal primer**: GitHub *Private Vulnerability Reporting* — halaman
   **Security → Report a vulnerability** di repo ini. Laporan hanya terlihat
   oleh pengelola sampai disetujui untuk diungkap.
2. **Kanal cadangan**: email ke **hlwone999@gmail.com** dengan subjek
   `[SECURITY] Transcendence <ringkasan singkat>`.

Sertakan dalam laporan:

- versi/commit, target build (wasm32/desktop, browser atau webview), dan OS;
- langkah reproduksi minimal (proyek contoh sangat membantu);
- proof-of-concept (HTML/CSS/JS yang memicu, permintaan HTTP, dsb.);
- dampak yang Anda nilai (apa yang bisa dilakukan penyerang, dari mana).

### Janji waktu respons (best-effort, proyek satu orang)

- Konfirmasi penerimaan laporan: ≤ 3 hari kerja.
- Triase (validasi, penilaian tingkat keparahan): ≤ 7 hari kerja.
- Perbaikan dirilis bersama advisory GitHub Security yang dikoordinasikan;
  Anda berhak meminta credit atau anonimitas.

## Cakupan

### Dalam cakupan

- Kebijakan HTML/CSS framework (XSS lewat `view!`, `Page::head`, `TrustedHtml`,
  `TrustedCss`, atribut event, tag SVG/animasi) di SSR dan DOM.
- CSP dan kebijakan resource (`ResourcePolicy`, allowlist origin, data URI).
- Dev server `transcendence serve`/`dev web` (path traversal, symlink escape,
  DNS rebinding, header respons, port).
- Protokol IPC webview (`nusa://`, validasi pesan wire, kunci origin).
- SSR (injection, escaping metadata, router).
- Renderer web/wasm (`nusa.js`, protokol patch) dan renderer native (tao/wry).
- CLI (scaffolding template, `licenses`, `serve`, penanganan path).
- Storage (path, validasi).

### Di luar cakupan

- Injeksi yang **disengaja** oleh kode aplikasi sendiri lewat `TrustedHtml`
  (escape hatch eksplisit; lihat `docs/csp.md`).
- Kerentanan di dependensi upstream (tao, wry, cssparser, dsb.) — laporkan ke
  proyeknya; kami memantau RustSec via CI (`cargo audit`).
- Dukungan mobile (Android/iOS) masih experimental (ADR-007).
- DoS lokal terhadap dev server dari proses di mesin yang sama.

## Riwayat keamanan

Temuan keamanan internal (SF-01..SF-12) direkam di `docs/audit/baseline.md`,
remediasinya dijelaskan di `CHANGELOG.md` dan `docs/migration.md`:

- **Phase 1**: SF-01/02/03/04/05/12 (tag animasi SVG, data URI, `<base>`,
  `http-equiv`, form action, namespace SVG).
- **Phase 2**: SF-06 (resource eksternal default-deny, CSP, tokenizer CSS).

Temuan audit eksternal 2026-12-10 (AUD-01..AUD-15) dan status remediasinya
dicatat di `docs/known-issues.md` (bagian "Temuan audit eksternal").
