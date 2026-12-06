# ADR-014: Validasi IPC dan kunci asal webview

Status: **Accepted** (diimplementasikan di Fase 2, 2026-12-06). Melengkapi ADR-008
(capability) dan ADR-010 (format kabel bersifat internal).

## Konteks

Interpreter `nusa.js` mengirim event ke Rust sebagai string
`id␟nama␟checked␟key␟value`. Sebelum Fase 2:

* `wire::decode_event` longgar: tanpa batas ukuran, nama event bebas, dan `checked`
  apa pun selain `"1"` dianggap `false`. Event sistem node 0 (`route`, `eval`) tidak
  divalidasi.
* Desktop: webview boleh berpindah ke situs mana pun (tautan, `location.href`, iframe).
  Halaman asing yang termuat ikut mendapat `window.ipc`, sehingga bisa mengirim event
  ke aplikasi.
* Hasil `js::eval` yang rusak tidak pernah menyelesaikan future-nya.

Pengukuran di WebKitGTK (wry 0.58): halaman `with_html` dimuat sebagai `about:blank`,
dan URI pada request IPC adalah URI **main frame**, bukan frame pengirim. Navigation
handler dipanggil untuk navigasi di semua frame.

## Keputusan

### 1. Decode ketat (`wire::parse_event`)

| Field | Aturan |
|---|---|
| pesan | ≤ `MAX_EVENT_BYTES` (1 MiB), tepat 5 field (value boleh berisi `␟`) |
| id | angka desimal `u32` (tanpa tanda, ≤ 10 digit) |
| nama | 1–64 karakter `[A-Za-z0-9_.:-]` |
| checked | `"0"` atau `"1"` |
| key | ≤ 64 karakter, tanpa karakter kontrol |
| node 0 | hanya `SYSTEM_EVENTS`: `ready`, `route`, `eval`, `js-error`, `open` |
| `route` | diawali `/`, ≤ 2048 byte, tanpa karakter kontrol |
| `eval` | `id␞ok\|err␞hasil` dengan id `u32` |

* Penolakan dilaporkan `diag::warn_once` per alasan (`EventError::reason` stabil),
  supaya pesan rusak yang berulang tidak membanjiri log.
* Hasil `eval` yang ditolak karena terlalu besar tetap diketahui id-nya dari awalan
  pesan, dan permintaannya digagalkan (`Err`), tidak menggantung.
* `decode_event` dipertahankan sebagai `parse_event(..).ok()` (kini sama ketatnya).
* Di JS, route tanpa `/` di depan (`#halaman`) dinormalisasi menjadi `/halaman` sebelum
  dikirim, sehingga perilaku lama tetap sama.

### 2. Kunci asal webview native (`nusa-native/src/origin.rs`)

* URL pertama yang terlihat (navigasi awal atau IPC pertama) dicatat sebagai asal
  halaman (*trust on first use*). Fragmen `#…` diabaikan saat membandingkan.
* `with_navigation_handler`: navigasi frame mana pun ke URL selain asal ditolak dan
  dilaporkan. Halaman maupun iframe asing tidak bisa dimuat, sehingga tidak ada kode
  asing yang bisa memanggil `window.ipc`.
* `with_new_window_req_handler`: selalu `Deny`.
* `with_ipc_handler`: pesan dari URI selain asal ditolak (lapis tambahan). URI ini
  milik main frame, jadi pertahanan utama terhadap iframe adalah kunci navigasi.

### 3. Tautan eksternal

* `nusa.externalLinks` (aktif di halaman native, mati di web) mencegat klik `a[href]`
  yang bukan `#…`.
  * `http:`, `https:`, dan `mailto:` dikirim sebagai event sistem `open`, lalu Rust
    memanggil `open_url`, yang memvalidasi URL lagi dan tidak memakai shell.
  * Skema lain diabaikan.
* Navigation handler **tidak** membuka browser sendiri; satu-satunya jalur adalah event
  `open` yang sudah divalidasi.

## Alternatif yang ditolak

* **Memuat halaman lewat protokol kustom (`nusa://app`) dan memeriksa origin
  berdasarkan skema:** perlu mengubah cara halaman dimuat di semua platform dan menguji
  ulang P1 (`pushState` WebKitGTK). Ditunda; TOFU sudah memberi jaminan yang sama untuk
  halaman `with_html`.
* **Allowlist domain untuk navigasi:** aplikasi Nusa adalah satu halaman. Belum ada
  kebutuhan memuat situs lain di webview yang sama.
* **Menolak `js-error` dan `ready` yang tidak diharapkan:** keduanya tidak mengubah
  state aplikasi; validasi bentuk pesan sudah cukup.

## Konsekuensi

* Aplikasi yang sengaja menavigasi webview desktop ke situs lain (mis.
  `location.href = "https://…"` lewat `js::eval`) kini diblokir. Gunakan
  `device::open_url`.
* Event kustom dengan nama di luar `[A-Za-z0-9_.:-]` atau lebih dari 64 karakter
  diabaikan (dengan diagnostik).
* TOFU bergantung pada navigasi awal/IPC pertama yang berasal dari halaman Nusa. Ini
  terjadi sebelum kode aplikasi berjalan, karena halaman awal dibangun dari HTML
  milik renderer.
* Verifikasi perilaku hanya di Linux (WebKitGTK). Windows (WebView2) dan macOS
  (WKWebView) lolos kompilasi, tetapi kunci navigasi belum dijalankan di sana (P4).

## Pengujian

* `tests_phase2.rs`:
  * `event_messages_are_strictly_validated`: 16 bentuk pesan ditolak, 5 event sistem
    sah diterima, serta batas nama, route, dan ukuran;
  * `oversized_eval_result_fails_the_pending_eval_instead_of_hanging`;
  * `runtime_ignores_unknown_system_events_and_route_still_normalizes`.
* `origin.rs`: asal pertama dikunci; URL lain, `file:`, dan URI kosong ditolak;
  fragmen diabaikan.
* E2E desktop (`tests/e2e/desktop-close.py`, WebKitGTK sungguhan):
  * `location.href`, iframe, dan `window.open` ke server lokal tidak menghasilkan satu
    permintaan pun, dan halaman tetap di `about:blank`;
  * klik tautan `https://` sampai ke `xdg-open` (palsu) dengan URL utuh;
  * tanpa kunci navigasi, tes ini gagal (diverifikasi).
* E2E web: aplikasi lama (route, event, eval) tetap lulus dengan decoder ketat.
