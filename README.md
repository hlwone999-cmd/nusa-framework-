# Nusa 🦀

**Framework UI untuk Rust: satu basis kode untuk Web, Android, iOS, dan Desktop (Windows, macOS, Linux).**

```rust
use nusa::prelude::*;

fn main() {
    nusa::launch(Config::new("Penghitung"), || {
        let count = Signal::new(0);            // setup: dijalankan sekali
        move || {                              // render: dijalankan tiap state berubah
            let c = count.clone();
            div()
                .child(h1().child(format!("Nilai: {}", count.get())))
                .child(button().child("+1").on_click(move || c.update(|n| *n += 1)))
                .into()
        }
    });
}
```

Kode yang sama dikompilasi menjadi:

| Perintah                                   | Hasil                                   |
|--------------------------------------------|-----------------------------------------|
| `cargo run` / `nusa run`                   | Aplikasi desktop native                 |
| `nusa build web`                           | Situs web (WebAssembly) di folder `dist/` |
| Build Android/iOS (lihat [Mobile](#mobile)) | Aplikasi `.apk` / `.ipa`                |

| Web (WASM di Chromium) | Desktop (Linux, GTK + WebKit) |
|---|---|
| ![web](docs/docs-web.png) | ![desktop](docs/docs-desktop.png) |

---

## Arsitektur

```
             ┌──────────────── kode aplikasi Anda (Rust) ────────────────┐
             │   Signal (state)  →  fungsi render  →  pohon Node (virtual) │
             └──────────────────────────────┬─────────────────────────────┘
                                            │
                           nusa-core::Runtime (diff pohon lama vs baru)
                                            │  daftar Patch minimal
                     ┌──────────────────────┴──────────────────────┐
                     ▼                                             ▼
          nusa-web (wasm32)                              nusa-native (wry + tao)
     Rust berjalan di browser,                  Rust berjalan native; UI digambar
     patch diterapkan ke DOM                    webview bawaan OS:
                                                • Windows  → WebView2
                                                • macOS/iOS → WKWebView
                                                • Linux    → WebKitGTK
                                                • Android  → Android WebView
                     └──────────── nusa.js (interpreter patch yang sama) ───┘
```

* **`nusa-core`**: tanpa dependensi. Berisi `Signal`, virtual node, builder HTML, mesin diff (dengan dukungan *key*), SSR, dan format pesan.
* **`nusa-web`**: renderer browser via `wasm-bindgen`.
* **`nusa-native`**: renderer desktop & mobile via [`wry`](https://github.com/tauri-apps/wry) / [`tao`](https://github.com/tauri-apps/tao) (fondasi yang sama dengan Tauri).
* **`nusa`**: crate yang Anda pakai. Memilih backend otomatis berdasarkan target kompilasi.
* **`nusa-cli`**: perintah `nusa new`, `nusa run`, `nusa build web`, `nusa serve`.

Seluruh logika aplikasi selalu **Rust**. JavaScript hanya interpreter kecil (±80 baris) yang menerapkan patch dan mengirim event balik.

---

## Mulai cepat

```bash
# Prasyarat web (sekali saja)
rustup target add wasm32-unknown-unknown
cargo install wasm-bindgen-cli --version 0.2.130

# Pasang CLI dari repo ini
cargo install --path crates/nusa-cli

# Buat proyek
NUSA_PATH=/path/ke/nusa nusa new aplikasiku
cd aplikasiku

nusa run                 # desktop
nusa build web           # web → dist/
nusa serve               # buka http://localhost:8080
```

Jalankan contoh di repo ini:

```bash
cargo run -p todo                                    # desktop
cd examples/todo && nusa build web && nusa serve     # web
```

Prasyarat desktop Linux: `libwebkit2gtk-4.1-dev libgtk-3-dev libsoup-3.0-dev libxdo-dev`.
Windows dan macOS tidak butuh apa-apa tambahan.

---

## Panduan API

### State: `Signal<T>`

```rust
let nama = Signal::new(String::from("Budi"));
nama.get();                   // baca (clone)
nama.with(|s| s.len());       // baca tanpa clone
nama.set("Ani".into());       // ganti → UI dirender ulang
nama.update(|s| s.push('!')); // ubah di tempat → UI dirender ulang
let salinan = nama.clone();   // berbagi state yang sama (untuk closure)
```

### Elemen

```rust
div()
    .id("utama")
    .class("kartu").class_if("aktif", aktif)
    .style("padding: 8px")
    .attr("data-x", "1")
    .flag("disabled", !boleh)                  // atribut boolean
    .child("teks").child(42).child(Some(span()))
    .children(items.iter().map(|i| li().key(i.id).child(&i.nama)))
```

Fungsi tag tersedia untuk `div span p a img h1–h4 button input textarea label form select option ul ol li section article header footer nav main_ aside strong em small code pre br hr table thead tbody tr th td`. Tag lain: `el("video")`.

### Event

```rust
button().on_click(move || ...)
input().on_input(move |nilai: String| ...)
input().attr("type", "checkbox").on_toggle(move |dicentang: bool| ...)
form().on_submit(move || ...)                // preventDefault otomatis
input().on_key(move |tombol: String| ...)    // "Enter", "Escape", ...
div().on("mouseenter", move |e: Event| ...)  // event apa pun
```

### Komponen

Komponen adalah fungsi biasa:

```rust
fn kartu(judul: &str, isi: Element) -> Element {
    div().class("kartu").child(h3().child(judul)).child(isi)
}
```

### Timer

```rust
nusa::launch(config, || {
    let detik = Signal::new(0);
    let d = detik.clone();
    interval(1000, move || d.update(|n| *n += 1));   // panggil di dalam setup
    move || p().child(detik.get()).into()
});
```

### Daftar dengan `key`

Beri `.key(...)` pada setiap item daftar dinamis. Elemen dengan key yang sama akan **dipindah**, tidak dibuat ulang, sehingga fokus input dan status lainnya tetap terjaga.

### Server-side rendering

```rust
let html = nusa::ssr::render_page("Beranda", CSS, &halaman());
```

---

## Mobile

`nusa-native` memakai `tao` + `wry`, yang mendukung Android dan iOS. Toolchain mobile
paling mudah disiapkan dengan [`cargo-mobile2`](https://github.com/tauri-apps/cargo-mobile2):

```bash
cargo install --git https://github.com/tauri-apps/cargo-mobile2
cargo mobile init        # pilih template "wry"
```

Tambahkan `tao` dan `wry` (versi sama dengan `nusa-native`) sebagai dependensi langsung, karena macro binding Android mereka merujuk crate tersebut. Lalu ganti isi fungsi aplikasi di `src/lib.rs` hasil template dengan pemanggilan Nusa.

> ⚠️ Langkah mobile di bawah mengikuti dokumentasi wry/tao, tetapi **belum diuji** sampai jadi APK/IPA di versi ini.


```rust
use nusa::prelude::*;

#[cfg(target_os = "android")]
fn init() {
    // nama paket & library disesuaikan dengan proyek Anda
    tao::android_binding!(com_contoh, aplikasiku, WryActivity, wry::android_setup, _start_app);
    wry::android_binding!(com_contoh, aplikasiku);
}

pub fn start_app() {
    nusa::launch(Config::new("Aplikasiku"), || { /* ... */ });
}
```

Lalu:

```bash
cargo android run      # butuh Android SDK + NDK
cargo apple open       # butuh macOS + Xcode
```

---

## Status pengujian

| Platform | Status di versi ini |
|---|---|
| Inti (diff, signal, SSR, wire) | ✅ 9 unit test lulus |
| Web (WASM) | ✅ Diuji end-to-end di Chromium: tambah, centang, filter, hapus |
| Desktop Linux | ✅ Dijalankan; klik dan timer bekerja |
| Windows | ✅ Lolos `cargo check` (belum dijalankan) |
| Android | ✅ Lolos `cargo check` (belum di-build jadi APK) |
| macOS / iOS | ⚠️ Butuh SDK Apple; belum diverifikasi |

## Keterbatasan & rencana

* Seluruh pohon dirender ulang setiap ada perubahan state (lalu di-diff). Cepat untuk UI biasa; untuk daftar ribuan item perlu reaktivitas granular (rencana).
* Belum ada macro `view!` bergaya JSX, routing, async/fetch bawaan, atau hot reload.
* Akses API native (kamera, file, notifikasi) belum dibungkus; bisa memakai crate `wry`/`tao` langsung.
* `Signal` hanya untuk thread UI (`!Send`).

## Struktur repo

```
crates/
  nusa-core/     inti tanpa dependensi (+ src/js/nusa.js)
  nusa-web/      renderer browser
  nusa-native/   renderer desktop & mobile
  nusa/          crate facade
  nusa-cli/      CLI `nusa`
examples/
  counter/       penghitung + timer
  todo/          aplikasi todo lengkap
```

Lisensi: MIT OR Apache-2.0
