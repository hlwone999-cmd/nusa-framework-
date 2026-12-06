# ADR-008: Capability API dan izin

Status: **Accepted** (aturan P0; model capability diimplementasikan di Fase 3,
2026-12-06 — lihat bagian akhir).

Aturan P0 yang sudah berlaku:
* Fitur yang tidak didukung platform mengembalikan error eksplisit (`Unsupported`),
  bukan no-op diam-diam.
* `open_url` hanya menerima skema `http`, `https`, `mailto`, dan tidak melewati shell.

Usulan P1: `device::capabilities()` yang dapat diperiksa saat runtime, tipe error
bersama `DeviceError { Unsupported, PermissionDenied, Platform(String) }`, dan state izin
(`granted`/`denied`/`prompt`) untuk clipboard, notifikasi, geolokasi, kamera.

## Implementasi `open_url` (P0)

* Allowlist skema: `http`, `https`, `mailto` (`OPEN_URL_SCHEMES`, `check_open_url`).
  Spasi, karakter kontrol, `"`, `^`, `` ` `` ditolak; URL selalu satu argumen.
* Windows memakai `rundll32 url.dll,FileProtocolHandler` (tanpa `cmd /C start`, yang
  menafsirkan `&`, `|`, `^`). macOS `open`, Linux `xdg-open`, tanpa shell.
* Penutupan jendela diuji di Xvfb: `tests/e2e/desktop-close.py`.

## Model capability (Fase 3)

`nusa_core::device` (diekspor ulang sebagai `nusa::device`, ditambah `platform` dan
`open_url`):

* `DeviceError { kind: DeviceErrorKind, message }` dengan `Unsupported`,
  `PermissionDenied`, `Platform`; `From<DeviceError> for String` agar `?` di kode lama
  tetap jalan.
* `capabilities() -> Capabilities` (`supports`, `supported`) untuk `ClipboardRead`,
  `ClipboardWrite`, `Notifications`, `Geolocation`, `Vibrate`. Deteksi **saat runtime**
  di halaman, bukan dari nama platform, karena isi webview berbeda-beda.
* `permission(c) -> Result<Permission, DeviceError>`: `Granted`, `Denied`, `Prompt`,
  `Unsupported`, tanpa meminta izin. Memakai `Notification.permission` dan
  `navigator.permissions.query`; bila tidak tersedia, `Prompt` (clipboard-write:
  `Granted`).
* Pemetaan error JS: `NotAllowedError`, `SecurityError`, `PermissionDeniedError`, dan
  `GeolocationPositionError.PERMISSION_DENIED` → `PermissionDenied`; API tidak ada →
  `Unsupported`; selain itu → `Platform`. Kode JS dibungkus satu pembungkus yang
  memberi tanda `[nusa:<jenis>]` pada pesan error.
* `vibrate` kini `Unsupported` bila API tidak ada, dan `PermissionDenied` bila browser
  menolak (mis. tanpa aktivasi pengguna); sebelumnya diam-diam berhasil.

Kamera/mikrofon tidak dimasukkan (belum ada API `device` untuknya; pakai `js::eval`).

Bukti: tes unit lewat `TestApp::on_eval`; E2E Chromium dengan izin diberi
(`Granted`, lokasi terbaca), tidak diberi (`Prompt` → `PermissionDenied`), dan API
dihapus (`Unsupported`). WebKitGTK belum diuji otomatis untuk API ini (known issue P5).
