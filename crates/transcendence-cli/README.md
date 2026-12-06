# transcendence-cli

CLI **Transcendence Framework** (sebelumnya *Nusa*). Binary-nya bernama `nusa`.

```bash
nusa new aplikasi-ku      # proyek baru (bergantung pada crate `transcendence`)
cd aplikasi-ku
nusa run                  # desktop
nusa dev web              # web dengan muat ulang otomatis
nusa test                 # tes tanpa browser
nusa doctor               # periksa toolchain
```

`nusa new` memakai repo framework lokal bila ditemukan (`--nusa-path <repo>`,
variabel `NUSA_PATH`, atau repo tempat CLI dibangun). Bila tidak, proyek
bergantung pada `transcendence = "<versi CLI>"` dari crates.io. Template tidak
pernah memakai crate `nusa` di crates.io, yang milik proyek lain.

Dokumentasi lengkap: `docs/cli.md` di
https://github.com/hlwone999-cmd/nusa-framework-

## Lisensi

Copyright (c) 2026 Femas Syahrul Khusnaini. Dilisensikan di bawah
[MIT](LICENSE-MIT) atau [Apache-2.0](LICENSE-APACHE), sesuai pilihan Anda.
