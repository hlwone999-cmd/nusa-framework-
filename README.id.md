# Transcendence Framework 🦀

> **English:** [README.md](README.md) — README akar (bahasa Inggris, ADR-025) adalah versi acuan; terjemahan ini diperbarui mengikuti perubahan konten material.

**Framework UI untuk Rust: satu basis kode untuk Web dan Desktop.** Sebelumnya bernama *Nusa*.

> **Nama.** Crate framework bernama `transcendence`, `transcendence-core`, `transcendence-macros`,
> `transcendence-web`, `transcendence-native`, dan `transcendence-cli`. Perintah CLI bernama `transcendence`.
> Identifier runtime lama (`window.nusa`, `nusa.js`, `NUSA_*`, `[nusa:*]`) dipertahankan sebagai
> *legacy compatibility identifiers*. Crate `nusa` di crates.io **bukan** bagian dari framework ini.
>
> **Status rilis.** Crate belum dipublikasikan ke crates.io. Target rilis awal: Web (Chromium) dan
> Linux; Windows/macOS beta, Android/iOS eksperimental. Lihat [docs/distribution.md](docs/distribution.md).

```rust
use transcendence::prelude::*;

fn main() {
    transcendence::launch(Config::new("Penghitung"), || {
        let count = Signal::new(0);            // setup: dijalankan sekali
        move || {                              // render: dijalankan tiap state berubah
            let c = count.clone();
            view! {
                <div>
                    <h1>"Nilai: " {count.get()}</h1>
                    <button on:click={move || c.update(|n| *n += 1)}>"+1"</button>
                </div>
            }
        }
    });
}
```

| Perintah | Hasil |
|---|---|
| `cargo run` / `transcendence run` | Aplikasi desktop native |
| `transcendence build web` | Situs web (WebAssembly) di folder `dist/` |
| `transcendence dev` / `transcendence dev web` | Build ulang otomatis saat kode disimpan |
| Build Android/iOS (lihat [Mobile](#mobile)) | Aplikasi `.apk` / `.ipa` |

| Web (WASM di Chromium) | Desktop (Linux, GTK + WebKit) |
|---|---|
| ![web](docs/showcase-web.png) | ![desktop](docs/showcase-desktop.png) |

## Fitur

* **`view!`**: sintaks mirip JSX, dicek saat kompilasi dengan pesan error yang menunjuk lokasi.
* **Reaktivitas granular**: `Signal`, `computed`, `effect`, `batch`. Hanya komponen yang membaca sinyal yang berubah yang dirender ulang (1 dari 10.000 baris: ±0,001 ms).
* **`memo`**: lewati render dan diff bagian yang tidak berubah di render akar.
* **Router** dengan parameter (`/user/:id`), wildcard, query, redirect, guard, nested route + layout, 404, *back*/*forward* di web dan desktop, dan URL langsung.
* **Async**: `spawn`, `time::sleep`, dan klien `http` lintas platform.
* **Penyimpanan permanen**: `localStorage` di web, file di desktop/mobile.
* **API perangkat**: clipboard, notifikasi, geolokasi, getar, buka URL, plus `js::eval` untuk Web API apa pun (kamera, sensor, audio).
* **Komponen** stateless dengan props (`<Kartu judul="..."/>`) dan komponen stateful (`component(..)`) dengan lifecycle `on_mount`/`on_cleanup`/`on_unmount`.
* **SSR**: render ke HTML untuk halaman statis/SEO.
* **Live reload** (`transcendence dev`, notifikasi filesystem), `transcendence doctor`, dan mode debug (`NUSA_DEBUG=1`).
* **Aman secara bawaan**: teks/atribut selalu di-escape, atribut event mentah dan URL `javascript:` ditolak (SSR dan DOM), `open_url` hanya http/https/mailto.
* **Lifecycle jelas**: task dan interval milik komponen otomatis dibatalkan saat unmount; aplikasi web bisa di-`dispose`.
* **Keyed diff minimal**: perpindahan dihitung dengan LIS dan `InsertBefore` (prepend ke 10.000 baris: 7 patch, bukan 10.007).

---

## Arsitektur

```
             ┌──────────────── kode aplikasi Anda (Rust) ─────────────────┐
             │ Signal → render (view!/memo) → pohon Node · task async/HTTP │
             └──────────────────────────────┬──────────────────────────────┘
                                            │
                     transcendence-core::Runtime (diff pohon lama vs baru, router)
                                            │  daftar Patch minimal + perintah
                     ┌──────────────────────┴──────────────────────┐
                     ▼                                             ▼
          transcendence-web (wasm32)                              transcendence-native (wry + tao)
     Rust berjalan di browser,                  Rust berjalan native; UI digambar
     patch diterapkan ke DOM,                   webview bawaan OS:
     HTTP lewat fetch()                         • Windows  → WebView2
                                                • macOS/iOS → WKWebView
                                                • Linux    → WebKitGTK
                                                • Android  → Android WebView
                                                HTTP lewat klien Rust (ureq)
                     └──────────── nusa.js (interpreter patch yang sama) ───┘
```

| Crate | Isi |
|---|---|
| `transcendence-core` | Tanpa dependensi: `Signal`, virtual node, diff, memo, router, executor async, jembatan JS, storage, SSR |
| `transcendence-macros` | Macro `view!` |
| `transcendence-web` | Renderer browser (`wasm-bindgen`) |
| `transcendence-native` | Renderer desktop & mobile ([`wry`](https://github.com/tauri-apps/wry)/[`tao`](https://github.com/tauri-apps/tao), fondasi yang sama dengan Tauri) |
| `transcendence` | Crate yang Anda pakai; memilih backend otomatis berdasarkan target |
| `transcendence-cli` | Perintah `transcendence` |

Seluruh logika aplikasi selalu **Rust**. JavaScript hanya interpreter kecil yang menerapkan patch dan mengirim event balik.

---

## Mulai cepat

```bash
# Prasyarat web (sekali saja)
rustup target add wasm32-unknown-unknown
cargo install wasm-bindgen-cli --version 0.2.130

# Pasang CLI dari repo ini
cargo install --path crates/transcendence-cli

# Buat proyek (memakai repo tempat CLI dibangun; atau --transcendence-path /path/ke/repo)
transcendence new aplikasiku
cd aplikasiku

transcendence doctor              # periksa toolchain (Rust, wasm-bindgen, WebKitGTK/WebView2, ...)
transcendence dev                 # desktop, dijalankan ulang otomatis saat kode disimpan
transcendence dev web             # web di http://localhost:8080, dimuat ulang otomatis
transcendence test                # tes TestApp bawaan template (tanpa browser)
transcendence build web --release # build produksi → dist/
```

Semua perintah dan kode keluarnya: [docs/cli.md](docs/cli.md).

Contoh di repo ini:

```bash
cargo run -p showcase                    # semua fitur: router, HTTP, storage, perangkat
cargo run -p todo                        # aplikasi todo (API builder)
cargo run -p counter                     # penghitung + timer
cd examples/showcase && transcendence dev web     # versi web
cargo run --release -p transcendence-core --example bench   # benchmark diff
```

Prasyarat desktop Linux: `libwebkit2gtk-4.1-dev libgtk-3-dev libsoup-3.0-dev libxdo-dev`.
Windows dan macOS tidak butuh apa-apa tambahan.

---

## Panduan

### `view!`

```rust
view! {
    <div class="kartu" class:aktif={aktif} id="utama" data-x={42}>
        <h1>"Halo, " {nama} "!"</h1>                          // teks dalam "..." , ekspresi dalam {...}
        <input type="text" value={teks.get()} on:input={move |v| t.set(v)} />
        <input type="checkbox" checked={selesai} on:toggle={move |on| ...} />
        <button on:click={move || ...} disabled={!boleh}>"Simpan"</button>
        <form on:submit={move || ...}>...</form>               // preventDefault otomatis
        <input on:key={move |tombol| if tombol == "Enter" { ... }} />
        <div on:mouseenter={move |e: Event| ...}></div>         // event apa pun
        {daftar.iter().map(|x| view! { <li key={x.id}>{&x.nama}</li> }).collect::<Vec<_>>()}
        {tampil.then(|| view! { <p>"Muncul bila tampil"</p> })}
        <Kartu judul="Info" jumlah={3}><p>"isi"</p></Kartu>
    </div>
}
```

* Atribut `bool` (`disabled={x}`) muncul hanya bila `true`; `Option` muncul bila `Some`.
* Beberapa elemen akar menghasilkan `Vec<Node>`.
* API builder (`div().class("x").child(...)`) tetap tersedia dan bisa dicampur.

### Komponen

```rust
#[derive(Default)]
struct Kartu { judul: String, jumlah: i32, children: Vec<Node> }

impl Component for Kartu {
    fn render(self) -> Node {
        view! { <section class="kartu"><h3>{self.judul}</h3>{self.children}</section> }
    }
}
```

Fungsi biasa yang mengembalikan `Node` juga bisa dipakai sebagai komponen: `{kartu("judul")}`.

#### Komponen stateful dan lifecycle

`component(props, setup)`: `setup` dijalankan **sekali** per instance, lalu fungsi render
yang dikembalikannya hanya dijalankan ulang bila sinyal yang dibacanya berubah.

```rust
fn penghitung(awal: i32) -> ComponentNode {
    component(awal, |awal| {                       // props: Signal<i32>
        let n = Signal::new(awal.get());
        let dobel = computed({ let n = n.clone(); move || n.get() * 2 });
        on_mount(|| { /* DOM sudah terpasang */ });
        on_cleanup(|| { /* saat unmount */ });
        spawn(async { /* dibatalkan otomatis saat unmount */ });
        move || {
            let n2 = n.clone();
            button().child(format!("{} ({})", n.get(), dobel.get()))
                .on_click(move || n2.update(|x| *x += 1))
                .into()
        }
    })
}
// pakai: div().child(penghitung(3)) atau di daftar: penghitung(k).key(k)
```

`effect(f)` menjalankan `f` setiap kali sinyal yang dibacanya berubah; `batch(f)` menunda
effect sampai `f` selesai; `untrack(f)` membaca tanpa berlangganan. Detail: [ADR-011](docs/adr/011-fine-grained-reactivity.md).

### State

```rust
let nama = Signal::new(String::from("Budi"));
nama.get();                   // baca (clone)
nama.with(|s| s.len());       // baca tanpa clone
nama.set("Ani".into());       // ganti → render yang membaca `nama` diulang
nama.update(|s| s.push('!')); // ubah di tempat → idem
let salinan = nama.clone();   // berbagi state yang sama (untuk closure)
```

### Performa: `memo` dan `key`

Setiap perubahan sinyal menjalankan ulang render yang membacanya, lalu Nusa mengirim hanya perbedaannya. Cara tercepat untuk daftar besar adalah komponen per baris (`component(..).key(k)`) dengan sinyal per baris. Di render akar tanpa komponen, bungkus item dengan `memo` agar item yang tidak berubah **tidak dirender dan tidak di-diff** sama sekali:

```rust
ul().children(items.iter().map(|it| {
    let it2 = it.clone();
    memo(it, move || view! { <li>{&it2.nama}</li> }).key(it.id)   // deps = it
}))
```

Masukkan ke `deps` (argumen pertama, harus `Hash`) semua nilai yang dipakai di dalamnya. Beri `key` pada item daftar dinamis agar elemen dipindah, bukan dibuat ulang.

Hasil `cargo run --release -p transcendence-core --example bench` (10.000 baris, mengubah 1 baris; median dari 40 iterasi; rentang antara runner CI dan sandbox lokal; protokol [docs/benchmark.md](docs/benchmark.md), baseline [docs/benchmark-baseline.md](docs/benchmark-baseline.md)):

| | Waktu per pembaruan |
|---|---|
| Render akar, tanpa memo | 14,5–21,0 ms |
| Render akar, dengan memo | 2,5–4,4 ms |
| Komponen per baris | ≈0,001 ms |

Angka ini mengukur sisi Rust (render + diff + serialisasi patch), bukan waktu DOM browser.

### Router

```rust
let halaman = Router::new()
    .route("/", |_| beranda())
    .route("/user/:id", |p| profil(p.get("id")))
    .route("/file/*", |p| file(p.get("*")))
    .fallback(|| view! { <p>"404"</p> });

view! {
    <div>
        <nav>{link("/", "Beranda")} {link("/user/7", "Profil")}</nav>   // kelas `aktif` otomatis
        {halaman.view()}
    </div>
}
// Dari kode: navigate("/user/7");   Path aktif: transcendence::router::current()
```

Pengalihan, akses terbatas, dan sub-halaman:

```rust
Router::new()
    .redirect("/profil", "/user/1")                       // replace: tidak masuk riwayat
    .guard("/admin/*", |_| if login() { Ok(()) } else { Err("/login".into()) })
    .nest("/admin", Router::new()
        .route("/", |_| dasbor())
        .route("/user/:uid", |p| admin_user(p.get("uid")))
        .layout(|isi| view! { <main>{isi}</main> }))
    .view();

navigate(&router::url("/cari", &[("q", "kopi susu")]));  // "/cari?q=kopi%20susu"
router::query().get("q");                                // Some("kopi susu"), sudah di-decode
router::back(); router::forward(); router::replace("/x");
```

Di web, route disimpan di URL (`#/user/7`), sehingga tombol *back* browser dan tautan langsung berfungsi. Di desktop, riwayat *back*/*forward* disimpan di memori webview. Route selalu dalam bentuk kanonis (`/a/` → `/a`, spasi → `%20`); `Params::get` dan `query()` mengembalikan nilai yang sudah di-*decode* (ADR-015).

### Menguji aplikasi tanpa browser

```rust
use transcendence::testing::TestApp;

let app = TestApp::new(app);            // fungsi setup yang sama dengan transcendence::launch
app.click("#tambah")?;                 // event menggelembung seperti di DOM
app.input("#nama", "Ani")?;
assert_eq!(app.text("#salam").as_deref(), Some("Halo, Ani"));
app.navigate("/user/7"); app.back();
app.on_eval(|kode| Ok("42".into()));   // jawaban untuk transcendence::js::eval
app.assert_text("ul.daftar > li.aktif", "Ani");  // gagal dengan pesan + HTML
app.advance(1000);                     // jalankan interval yang jatuh tempo (jam palsu)
```

`TestApp` memakai renderer DOM di memori yang memenuhi kontrak renderer yang sama dengan web dan desktop (ADR-005). CSS, layout, dan perilaku bawaan browser tetap butuh uji E2E. Panduan lengkap: [docs/testing.md](docs/testing.md).

### Async dan HTTP

```rust
spawn(async move {
    loading.set(true);
    match transcendence::http::get("https://api.example.com/data").await {
        Ok(r) if r.ok() => data.set(r.body),
        Ok(r) => error.set(format!("HTTP {}", r.status)),
        Err(e) if e.is_timeout() => error.set("Server tidak menjawab".into()),
        Err(e) => error.set(e.to_string()),
    }
    loading.set(false);
});

transcendence::time::sleep(500).await;
transcendence::http::post_json(url, r#"{"nama":"Ani"}"#).await;
transcendence::http::send(
    Request::new("PUT", url)
        .header("Authorization", "Bearer ...")
        .body("...")
        .timeout(Duration::from_secs(5))      // bawaan 30 dtk
        .max_response_bytes(1024 * 1024),     // bawaan 10 MiB
).await;
```

Task berjalan di thread UI, sehingga boleh memegang `Signal`. Perubahan state di dalamnya otomatis memperbarui layar. Di web, permintaan lintas domain tunduk pada aturan CORS browser.

Kegagalan HTTP berupa `transcendence::http::Error` dengan `kind`: `InvalidRequest` (mis. skema selain http/https), `Timeout`, `Canceled`, `TooLarge`, `Network`, `Decode`, `Unsupported`. Task yang dibatalkan (komponen di-unmount) ikut membatalkan permintaannya: di web lewat `AbortController`, di desktop pada titik periksa berikutnya. Task yang lama memblokir thread UI dilaporkan lewat diagnostik; pecah loop panjang dengan `task::yield_now().await`, dan lihat task yang menggantung dengan `task::snapshot()`.

### Penyimpanan permanen

```rust
transcendence::storage::set("tema", "gelap")?;      // Result<(), StorageError>
let tema = transcendence::storage::get("tema");     // Option<String>
transcendence::storage::remove("tema")?;
```

Bila penulisan gagal (disk penuh, kuota browser, izin), `set` mengembalikan error dan nilai lama tetap berlaku. Di desktop/mobile, file ditulis atomik (file sementara + `fsync` + rename). File yang rusak disalin ke `storage.tsv.corrupt-<waktu>` sebelum ditimpa. File yang ada tetapi tidak bisa dibaca membuat storage hanya-baca (`StorageErrorKind::Unavailable`) agar isinya tidak hilang.

Lokasi: `localStorage` (web), atau `<folder data>/<app_id>/storage.tsv` di desktop/mobile. Atur `app_id` dengan `Config::new("...").app_id("com.contoh.aplikasi")` (segmen `[A-Za-z0-9_-]` dipisah titik; divalidasi saat start), dan timpa folder data dengan `NUSA_DATA_DIR`.

### API perangkat

```rust
use transcendence::device;
device::platform();                              // "web" | "windows" | "macos" | "linux" | "android" | "ios"
device::open_url("https://rust-lang.org")?;    // hanya http, https, mailto
device::clipboard_write("teks").await?;
device::clipboard_read().await?;
device::notify("Judul", "Isi").await?;
let (lat, lon) = device::geolocation().await?;
device::vibrate(200).await?;

// Dukungan dan izin diperiksa saat runtime (ADR-008):
use transcendence::device::{Capability, DeviceErrorKind, Permission};
if device::capabilities().await.supports(Capability::Geolocation) {
    match device::geolocation().await {
        Ok((lat, lon)) => {}
        Err(e) if e.kind == DeviceErrorKind::PermissionDenied => {}  // atau Unsupported / Platform
        Err(_) => {}
    }
}
let izin = device::permission(Capability::Notifications).await;  // Ok(Granted | Denied | Prompt | Unsupported)

// Web API lain (kamera, sensor, audio, ...) lewat jembatan JS:
let lebar = transcendence::js::eval("return window.innerWidth").await?;
let kamera = transcendence::js::eval("const s = await navigator.mediaDevices.getUserMedia({video:true}); return s.id").await;
```

Pakai `transcendence::js::quote(teks)` untuk menyisipkan string Rust ke kode JS dengan aman.

### Timer

```rust
let jam = interval(1000, move || detik.update(|n| *n += 1));   // panggil di dalam setup
// jam.cancel();  untuk menghentikannya

let tugas = spawn(async move { /* ... */ });
tugas.abort();   // batalkan; tugas.status() → Pending/Completed/Aborted/Panicked
```

Saat jendela ditutup (desktop) atau `AppHandle::dispose()` dipanggil (web), semua task dan interval dibatalkan. Di desktop semua interval dilayani satu thread penjadwal; tick yang tertinggal saat UI sibuk digabung, tidak menumpuk.

### Server-side rendering

```rust
let html = transcendence::ssr::render_page("Beranda", CSS, &halaman());
let ketat = transcendence::ssr::try_render_to_string(&halaman())?;   // error pada atribut/tag yang ditolak
```

`render_to_string` membuang tag/atribut berbahaya (dengan peringatan); `try_render_to_string` menolaknya. Hanya HTML statis (tanpa hydration).

### Web: memasang dan melepas aplikasi

```rust
let app = transcendence::backend::mount(config, setup)?;   // Result<AppHandle, WebError>
app.dispose();                                     // lepas DOM, listener, task, interval
```

### Debug

`NUSA_DEBUG=1 cargo run` mencetak setiap event dari webview, menampilkan error JavaScript di terminal, dan menyimpan halaman yang dihasilkan ke folder temp. Di build debug, devtools webview juga aktif (klik kanan → Inspect).

---

## Mobile

`transcendence-native` memakai `tao` + `wry`, yang mendukung Android dan iOS. Toolchain mobile
paling mudah disiapkan dengan [`cargo-mobile2`](https://github.com/tauri-apps/cargo-mobile2):

```bash
cargo install --git https://github.com/tauri-apps/cargo-mobile2
cargo mobile init        # pilih template "wry"
```

Tambahkan `tao` dan `wry` (versi sama dengan `transcendence-native`) sebagai dependensi langsung, karena macro binding Android mereka merujuk crate tersebut. Lalu ganti isi fungsi aplikasi di `src/lib.rs` hasil template dengan pemanggilan Nusa.

> ⚠️ Langkah mobile di bawah mengikuti dokumentasi wry/tao, tetapi **belum diuji** sampai jadi APK/IPA.

```rust
use transcendence::prelude::*;

#[cfg(target_os = "android")]
fn init() {
    // nama paket & library disesuaikan dengan proyek Anda
    tao::android_binding!(com_contoh, aplikasiku, WryActivity, wry::android_setup, _start_app);
    wry::android_binding!(com_contoh, aplikasiku);
}

pub fn start_app() {
    // Di Android, app_id harus sama dengan nama paket (dipakai untuk folder data).
    transcendence::launch(Config::new("Aplikasiku").app_id("com.contoh.aplikasiku"), || { /* ... */ });
}
```

```bash
cargo android run      # butuh Android SDK + NDK
cargo apple open       # butuh macOS + Xcode
```

---

## Status pengujian

| Area | Status |
|---|---|
| Inti | ✅ 304 tes di workspace (termasuk doc-test): router (normalisasi, encoding, redirect/guard/nested, riwayat), kontrak renderer lewat `TestApp` (selektor, assertion, jam palsu interval, cleanup per komponen), capability perangkat, grafik reaktif (computed, effect, batch, diamond), lifecycle dan urutan cleanup, pembatalan task/interval saat unmount, keadilan executor (anggaran poll), validasi HTTP dan pesan IPC, isolasi route/perintah/timer antar-runtime, key ganda, reuse NodeId, urutan patch, keyed diff LIS dengan jumlah perpindahan optimal, ribuan operasi daftar acak dicek terhadap DOM tiruan, kebijakan keamanan, SSR |
| `view!` | ✅ 4 tes + 5 tes span diagnostik + 12 kasus compile-fail (`trybuild`); grammar di [docs/view-macro.md](docs/view-macro.md) |
| Web (WASM) | ✅ E2E Chromium (`tests/e2e/web.mjs`): storage setelah reload, router + back/forward + redirect (replace) + URL langsung + 404, capability (izin diberi/tidak diberi/API tidak ada), jam diagnostik tahan perubahan jam sistem, HTTP async, timeout/batas ukuran/abort HTTP, kuota `localStorage`, mount → dispose → mount ulang, daftar komponen ber-key diurutkan ulang (op `ib`), proyek `transcendence new` lewat `transcendence serve` dan live reload `transcendence dev web` |
| Desktop Linux | ✅ Dijalankan: storage, router (riwayat back/forward identik dengan web), HTTP, jembatan JS; 21 interval pada satu thread timer; navigasi/iframe/popup ke URL asing diblokir dan tautan eksternal diteruskan ke `open_url`; tutup jendela → proses keluar bersih (`tests/e2e/desktop-close.py`) |
| CLI | ✅ 26 tes: argumen ketat (kode keluar 2), Cargo.toml/Cargo.lock/`cargo metadata` diurai benar, kecocokan `wasm-bindgen`, `doctor`, template, watcher notify dan polling (Linux, Windows, macOS), MIME, confinement path `serve` (termasuk symlink); CI menjalankan `transcendence doctor` dan `transcendence new` → `transcendence test` → `transcendence build web` |
| Windows | ✅ Lolos `cargo check` penuh, termasuk HTTPS (belum dijalankan) |
| Android | ⚠️ Experimental. Kontrak compile hijau (job CI "Mobile contract", Android ×3 target, termasuk fitur HTTP); aplikasi konsumen nyata (MiraiMirror) membangun APK yang berjalan dengan framework ini — artefak CI diaudit dan direproduksi independen (lihat di bawah); rantai perangkat install → launch → runtime masih menyusul |
| macOS / iOS | ⚠️ Experimental. Butuh SDK Apple; kontrak compile iOS hijau di runner CI macOS; belum ada verifikasi runtime |
| Notifikasi, geolokasi, getar | ⚠️ Capability, izin, geolokasi, getar diuji di Chromium; notifikasi dan webview desktop/mobile belum diuji otomatis |

### Bukti APK mobile (2026-12-14)

Aplikasi konsumen nyata — **MiraiMirror** ([karakter-ku](https://github.com/hlwone999-cmd/karakter-ku)) —
dibangun di atas framework ini dan APK-nya diaudit ujung ke ujung: artefak CI dibandingkan
berkas demi berkas dengan build sandbox independen yang mengikuti langkah CI yang sama.

* **APK CI valid:** manifest bersih (permission `INTERNET` saja, tanpa cleartext traffic), APK Signature
  Scheme v2 verified, 905 entri ZIP; UI dikirim di dalam runtime Rust (tanpa `assets/` terpisah).
* **Kesetaraan reproduksibel:** 4/4 berkas dex identik byte-per-byte dan seluruh 181 simbol dinamis
  `libmiraimirror.so` identik (diff nol) antara artefak CI dan build independen.
* **Jejak framework tertanam:** `wry 0.58.2`, `tao 0.38.0`, jalur sumber `transcendence-core`, 21 simbol
  jembatan JNI `Java_…_Rust_*`.
* **Temuan untuk di-upstream:** pin NDK di CI konsumen tidak efektif (NDK pre-installed runner yang
  menang), dan sertifikat debug berbeda tiap build — keystore rilis wajib sebelum distribusi.
* Status platform tetap Experimental (D2/ADR-019): validasi perangkat install → launch → runtime
  masih menyusul.

## Keterbatasan

* Reaktivitas granular berlaku per komponen. Render akar yang tidak dipecah menjadi komponen tetap merender seluruh pohonnya saat sinyal yang dibacanya berubah.
* `view!` belum punya sintaks tag untuk komponen stateful; sisipkan sebagai ekspresi `{penghitung(3)}`.
* Di desktop/mobile, route tidak tersimpan di URL (riwayat ada di memori dan hilang saat aplikasi ditutup), dan tombol *back* fisik Android belum terhubung ke router.
* Web: satu aplikasi per halaman (`window.nusa` global).
* `open_url` belum didukung di mobile.
* Live reload memuat ulang aplikasi, sehingga state di memori hilang (state di `storage` tetap ada).
* Pengamanan asal webview (navigasi/IPC) baru diverifikasi di Linux (WebKitGTK); di Windows dan macOS baru lolos build.
* `Signal` hanya untuk thread UI (`!Send`). Kerja berat di thread lain dikirim balik lewat `task::oneshot`.

Daftar lengkap: [docs/known-issues.md](docs/known-issues.md). Status stabilitas tiap API: [docs/api-status.md](docs/api-status.md). Perubahan: [CHANGELOG.md](CHANGELOG.md) dan [panduan migrasi](docs/migration.md). Keputusan desain: [docs/adr](docs/adr/README.md).

## Struktur repo

```
crates/
  transcendence-core/     inti tanpa dependensi (+ src/js/nusa.js, examples/bench.rs)
  transcendence-macros/   macro view!
  transcendence-web/      renderer browser
  transcendence-native/   renderer desktop & mobile
  transcendence/ crate facade (+ tests/view.rs)
  transcendence-cli/      CLI `transcendence`
examples/
  showcase/      router, HTTP, storage, API perangkat, view!
  todo/          aplikasi todo (API builder)
  counter/       penghitung + timer
tests/e2e/       uji browser (web.mjs), uji tutup jendela (desktop-close.py), fixture lifecycle
docs/            ADR, CLI, testing, grammar view!, benchmark, audit baseline, status API, migrasi, masalah diketahui
```

## Lisensi

Copyright (c) 2026 Femas Syahrul Khusnaini

Dilisensikan di bawah salah satu dari berikut, sesuai pilihan Anda:

* Apache License, Version 2.0 ([LICENSE-APACHE](LICENSE-APACHE))
* MIT License ([LICENSE-MIT](LICENSE-MIT))

Kecuali Anda menyatakan lain secara eksplisit, setiap kontribusi yang sengaja Anda
ajukan untuk dimasukkan ke proyek ini, sebagaimana didefinisikan dalam lisensi
Apache-2.0, dilisensikan ganda seperti di atas tanpa syarat tambahan.
