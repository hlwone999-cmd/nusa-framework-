# transcendence

**Transcendence Framework** (sebelumnya *Nusa*): framework UI reaktif untuk Rust.
Satu basis kode untuk web (WebAssembly) dan desktop (webview), dengan macro
`view!` bergaya JSX, sinyal reaktif berbutir halus, router, async, dan SSR statis.

```toml
[dependencies]
transcendence = "0.1"
```

```rust,no_run
use transcendence::prelude::*;

fn main() {
    transcendence::launch(Config::new("Penghitung"), || {
        let count = Signal::new(0);
        move || {
            let c = count.clone();
            view! {
                <button on:click={move || c.update(|n| *n += 1)}>
                    "Diklik " {count.get()} " kali"
                </button>
            }
        }
    });
}
```

## Status platform

| Platform | Status |
|---|---|
| Web (Chromium) | Target rilis awal |
| Linux desktop | Target rilis awal |
| Windows, macOS | Beta: lulus kompilasi di CI, belum divalidasi runtime |
| Android, iOS | Eksperimental |

## CLI

Perintah CLI masih bernama `nusa` (package `transcendence-cli`):
`nusa new`, `nusa run`, `nusa dev web`, `nusa build web`, `nusa test`, `nusa doctor`.

## Catatan nama

Crate `nusa` di crates.io **bukan** bagian dari framework ini. Beberapa
identifier runtime (`window.nusa`, `nusa.js`, variabel `NUSA_*`) masih memakai
nama lama.

Repository: https://github.com/hlwone999-cmd/nusa-framework-

## Lisensi

Copyright (c) 2026 Femas Syahrul Khusnaini. Dilisensikan di bawah
[MIT](LICENSE-MIT) atau [Apache-2.0](LICENSE-APACHE), sesuai pilihan Anda.
