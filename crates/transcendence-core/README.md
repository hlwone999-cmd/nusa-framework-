# transcendence-core

Bagian dari **Transcendence Framework** (sebelumnya *Nusa*): inti platform-agnostik: sinyal reaktif, owner/lifecycle, virtual node, diffing, router, executor async, dan SSR.

Ini crate implementasi. Aplikasi sebaiknya hanya bergantung pada crate facade
[`transcendence`](https://crates.io/crates/transcendence), yang memilih backend
sesuai target kompilasi dan mengekspor ulang API publik.

Versi crate ini dipatok persis (`=`) oleh crate framework lain karena semuanya
dirilis bersamaan.

Repository: https://github.com/hlwone999-cmd/nusa-framework-

## Lisensi

Copyright (c) 2026 Femas Syahrul Khusnaini. Dilisensikan di bawah
[MIT](LICENSE-MIT) atau [Apache-2.0](LICENSE-APACHE), sesuai pilihan Anda.
