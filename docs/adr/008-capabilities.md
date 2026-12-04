# ADR-008: Capability API dan izin

Status: **Proposed** (model capability lengkap). **Accepted** (aturan P0).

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
