# ADR-008: Capability API dan izin

Status: **Proposed** (model capability lengkap). **Accepted** (aturan P0).

Aturan P0 yang sudah berlaku:
* Fitur yang tidak didukung platform mengembalikan error eksplisit (`Unsupported`),
  bukan no-op diam-diam.
* `open_url` hanya menerima skema `http`, `https`, `mailto`, dan tidak melewati shell.

Usulan P1: `device::capabilities()` yang dapat diperiksa saat runtime, tipe error
bersama `DeviceError { Unsupported, PermissionDenied, Platform(String) }`, dan state izin
(`granted`/`denied`/`prompt`) untuk clipboard, notifikasi, geolokasi, kamera.
