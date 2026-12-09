# Panduan migrasi

* [Remediasi Phase 2 — resource eksternal dan CSP](#remediasi-phase-2--resource-eksternal-dan-csp)
* [Remediasi Phase 1 — keamanan HTML](#remediasi-phase-1--keamanan-html)
* [Fase 4 → Fase 5A](#fase-4--fase-5a)
* [Fase 3 → Fase 4](#fase-3--fase-4)
* [Fase 2 → Fase 3](#fase-2--fase-3)
* [Fase 1 → Fase 2](#fase-1--fase-2)
* [Fase P0 → Fase 1](#fase-p0--fase-1)
* [0.1 → fase P0](#01--fase-p0)

## Remediasi Phase 2 — resource eksternal dan CSP

Resource eksternal kini **ditolak secara default** (ADR-024, D15-b). URL relatif/
same-origin dan `data:` gambar raster tetap boleh. Origin eksternal harus
didaftarkan eksplisit per jenis resource:

```rust
use transcendence::prelude::*;
use transcendence_core::resource::ResourceKind;

let config = Config::new("Aplikasi")
    .allow_origin(ResourceKind::Image, "https://cdn.example.com")?
    .allow_origin(ResourceKind::Font, "https://cdn.example.com")?;
```

| Yang berubah | Dampak | Cara migrasi |
|---|---|---|
| `Config` mendapat field `resource_policy` | Struct literal `Config { .. }` perlu field baru; `Config::new` tidak berubah | Gunakan `Config::new(...).resource_policy(...)` atau `allow_origin` |
| CSS `url()`/`@import` eksternal | Ditolak oleh validator CSS | Daftarkan origin `Style`/`Image`/`Font`, atau self-host aset |
| `<link rel=stylesheet href=https://…>` | Ditolak kecuali origin `Style` terdaftar | Daftarkan origin, atau gunakan stylesheet same-origin |
| `<img>`, `<iframe>`, `<video>`, `<audio>`, `<object>`, `<embed>` eksternal | Ditolak sesuai jenis resource | Daftarkan `Image`/`Frame`/`Media` |
| `data:image/svg+xml`, `data:text/css`, data non-gambar | Ditolak | Gunakan gambar raster atau berkas same-origin |
| `style`/`<style>` dengan pola eksekusi/URL terlarang | Atribut/tag dibuang/diblokir | Gunakan CSS lokal dan properti yang didukung |
| CSP halaman native/web | `'unsafe-inline'`/`'unsafe-eval'` masih diizinkan sementara | Rencanakan migrasi SF-07/D15-c |
| SSR | Tidak ada header otomatis | Host wajib mengirim CSP dari `ResourcePolicy::csp_header()`; lihat `docs/csp.md` |

`href` pada `<a>`/`<area>` tetap navigasi biasa dan tidak terkena kebijakan
resource. `--allow-origin` pada `transcendence serve`/`dev web` hanya untuk CSP
dev server dan harus konsisten dengan allowlist aplikasi.

## Remediasi Phase 1 — keamanan HTML

Kebijakan HTML (`transcendence_core::policy`) kini menolak beberapa konstruksi
yang sebelumnya lolos, **identik di SSR dan DOM**. API tidak berubah
(`check_tag`/`check_attr` signature sama); yang berubah adalah keputusan
terima/tolak. Item yang kini ditolak/dibuang:

| Yang ditolak | Alasan | Cara migrasi |
|---|---|---|
| Tag `animate`, `set`, `animateTransform`, `animateMotion`, `discard` | Dapat mengubah `href`/atribut URL menjadi `javascript:` saat runtime (SF-01) | Gunakan animasi CSS/JS yang tidak mengubah URL; jangan andalkan atribut URL dinamis pada SVG |
| Tag `<base>` | Mengalihkan semua URL relatif ke host lain (SF-03) | Tetapkan URL absolut eksplisit pada tiap tautan/resource |
| Atribut `http-equiv` (`<meta http-equiv=…>`) | `<meta refresh>` dapat menavigasi ke host lain (SF-04) | Gunakan navigasi router Nusa (`navigate`) |
| `data:` non-gambar (SVG/XHTML/XML) pada atribut URL | Dapat mengeksekusi skrip di origin opaque (SF-02) | Pakai `data:image/png\|jpeg\|gif\|webp\|avif\|bmp\|ico\|apng`, atau sajikan berkas dari origin sendiri |
| `action`/`formaction` absolut atau protocol-relative (`//host`, `https://…`) | Form dapat mengirim data ke host lain (SF-05) | Gunakan URL relatif (`/kirim`) ke endpoint di origin yang sama |

Catatan kompatibilitas: `data:image/png` (dan gambar raster lain) tetap
didukung; `<svg>` beserta bentuk/teks di dalamnya tetap didukung dan kini
dirender di namespace SVG yang benar (sebelumnya salah sebagai XHTML — SF-12).

## Fase 4 → Fase 5A

Nama produk dan package berganti ke **Transcendence**. API tidak berubah; hanya
nama crate.

### Cargo.toml aplikasi

```toml
# sebelum
nusa = { path = "/repo/crates/nusa" }
# sesudah
transcendence = { path = "/repo/crates/transcendence" }
```

Jangan pernah memakai `nusa = "0.1"` dari crates.io: itu crate milik proyek lain.

### Kode Rust

| Sebelum | Sesudah |
|---|---|
| `use nusa::prelude::*;` | `use transcendence::prelude::*;` |
| `nusa::launch(...)` | `transcendence::launch(...)` |
| `nusa::testing::TestApp` | `transcendence::testing::TestApp` |
| `nusa_core::...` | `transcendence_core::...` (sebaiknya lewat `transcendence::...`) |
| `cargo test -p nusa-core` | `cargo test -p transcendence-core` |
| `cargo install --path crates/nusa-cli` | `cargo install --path crates/transcendence-cli` |

### Perintah CLI

| Sebelum | Sesudah |
|---|---|
| `nusa new app --nusa-path /repo` | `transcendence new app --transcendence-path /repo` |
| `nusa run`, `nusa dev web`, `nusa build web`, `nusa test`, ... | `transcendence run`, `transcendence dev web`, `transcendence build web`, `transcendence test`, ... |
| `target/debug/nusa` | `target/debug/transcendence` |

Executable `nusa` tidak dipasang lagi (tanpa alias). Hapus sendiri
`~/.cargo/bin/nusa` lama bila ada (`cargo uninstall nusa-cli`).

### Yang tetap sama (legacy compatibility identifiers)

`NUSA_PATH`, `NUSA_DATA_DIR`, `NUSA_DEBUG`, `window.nusa`, `nusa.js`, dan prefix
error `[nusa:*]`. Data storage aplikasi tidak berpindah lokasi.

## Fase 3 → Fase 4

Tidak ada perubahan API runtime (`nusa`, `nusa-core`, `nusa-web`, `nusa-native`). Yang
berubah adalah CLI dan perilaku `TestApp`.

### Skrip yang memanggil `nusa`

Argumen yang salah kini gagal dengan kode keluar **2**:

| Sebelum (kode 0 atau diabaikan) | Sesudah |
|---|---|
| `nusa` | kode 2, bantuan ke stderr |
| `transcendence build` | kode 2: `target build wajib diisi` |
| `nusa foo` | kode 2: `perintah tidak dikenal` |
| `transcendence build web --relase` | kode 2: `flag tidak dikenal: --relase` |
| `transcendence run -p` | kode 2: `-p membutuhkan nilai` |
| `transcendence serve dist ekstra` | kode 2: `argumen berlebih` |

Perbaiki argumennya. `transcendence --help` tetap kode 0. Untuk membedakan kegagalan build dari
salah pakai, periksa kode keluar: 1 untuk gagal, 2 untuk pemakaian salah.

`transcendence build web` kini menolak versi `wasm-bindgen` CLI yang berbeda dengan `Cargo.lock`
sebelum mulai build. Sebelumnya build gagal di tengah dengan pesan skema. Pasang versi
yang disebut di pesan:

```bash
cargo install wasm-bindgen-cli --version <versi di Cargo.lock> --locked
```

### Tes `TestApp`

* **Selektor tidak valid kini panic.** Sebelumnya `exists("a:hover")` hanya bernilai `false`. Pakai bentuk yang didukung (lihat [testing.md](testing.md#selektor)).
* **Spasi dan `>` kini bermakna keturunan dan anak.** Selektor seperti `"ul li"` dulu tidak pernah cocok; sekarang cocok.
* **Interval tidak lagi masuk ke antrean `timer::take_pending()` (Internal).** Interval di dalam `TestApp` kini berjalan di jam palsu. Ganti pemanggilan timer manual dengan `app.advance(ms)`:

  ```rust
  // sebelum
  for t in nusa_core::timer::take_pending() { (t.callback)(); }
  app.settle();
  // sesudah
  app.advance(1000);
  ```
* **Pengganti assertion manual.**
  * `assert_eq!(app.text(sel).as_deref(), Some(x))` boleh diganti `app.assert_text(sel, x)`, yang pesannya memuat HTML.
  * `exists(sel)` → `assert_exists(sel)`.

## Fase 2 → Fase 3

### `device::*` mengembalikan `DeviceError`

```rust
// sebelum
let r: Result<(), String> = device::clipboard_write("x").await;
// sesudah
match device::clipboard_write("x").await {
    Ok(()) => {}
    Err(e) if e.is_permission_denied() => tampilkan("izin ditolak"),
    Err(e) if e.is_unsupported() => sembunyikan_tombol(),
    Err(e) => tampilkan(&e.to_string()),
}
```

Fungsi yang memakai `?` dan mengembalikan `Result<_, String>` tetap terkompilasi
(`From<DeviceError> for String`). `vibrate` kini gagal (`Unsupported` /
`PermissionDenied`) alih-alih diam-diam berhasil; periksa dulu dengan
`device::capabilities().await.supports(Capability::Vibrate)` bila perlu.

### `Params::get` sudah di-*decode*

Hapus pemanggilan *decode* manual. Untuk membangun route dengan nilai bebas pakai
`router::url("/cari", &[("q", nilai)])`, bukan `format!`.

### Bentuk route

`router::current()` mengembalikan route kanonis: `"/a/"` → `"/a"`, `"//a"` → `"/a"`,
`"/satu dua"` → `"/satu%20dua"`. Bandingkan dengan `router::path()` (tanpa query) atau
cocokkan lewat `Router`/`match_path`, jangan dengan string mentah.

### Patch dan protokol v3 (renderer kustom)

`Patch::Navigate` punya field `replace` (`true` = ganti entri riwayat), dan ada
`Patch::Go { delta }`. Interpreter selain `nusa.js` harus menangani op `"nav"` dengan
id 0/1 dan op `"go"`, serta melaporkan `version: 3`. Renderer Rust sebaiknya memakai
`renderer::Driver` (ADR-005) daripada memanggil `Runtime` langsung.

### Enum yang bertambah varian

`Patch::Go` dan `policy::Violation::UnsafeStyle` baru. `match` lengkap atas kedua enum
perlu cabang tambahan (atau `_`).

### `style` yang ditolak

Nilai `style` yang memuat `expression(`, `javascript:`, `vbscript:`, `-moz-binding`,
`behavior:`, `</`, atau `<!--` kini dibuang. CSS aplikasi yang sah tidak terpengaruh.
CSS halaman SSR sebaiknya lewat `Page::css(TrustedCss::from_trusted(..))`.

## Fase 1 → Fase 2

### HTTP mengembalikan `http::Error`

```rust
// sebelum
let r: Result<Response, String> = nusa::http::get(url).await;
error.set(e);                       // e: String
// sesudah
let r: Result<Response, nusa::http::Error> = nusa::http::get(url).await;
error.set(e.to_string());           // atau: let s: String = e.into();
if e.is_timeout() { /* ... */ }     // e.kind: ErrorKind
```

Fungsi yang meneruskan error dengan `?` ke `Result<_, String>` tetap bisa dikompilasi
karena tersedia `From<http::Error> for String`.

### Field baru di `http::Request`

Literal struct perlu `..Default::default()`; builder (`Request::new(..).header(..)`)
tidak perlu diubah. Batas bawaan: timeout 30 dtk, body 10 MiB. Untuk unduhan besar atau
lambat:

```rust
Request::new("GET", url)
    .timeout(Duration::from_secs(120))
    .max_response_bytes(100 * 1024 * 1024)
```

### Permintaan yang kini ditolak

* Skema selain `http`/`https` (`file:`, `data:`, `javascript:`, …).
* Nilai header berisi CR, LF, atau NUL.
* Desktop/mobile: URL relatif (`/api`); pakai URL absolut.

Semuanya gagal dengan `ErrorKind::InvalidRequest` tanpa mengirim apa pun.

### `run_ready` dibatasi anggaran

Hanya untuk renderer pihak ketiga: `task::run_ready()` mem-poll paling banyak
`task::POLL_BUDGET` task, lalu memanggil notifier (`task::set_notifier`) bila masih ada
yang siap. Pasang notifier yang menjadwalkan `run_ready` lagi, atau panggil
`while task::run_ready() {}` bila memang ingin menguras antrean.

### Event IPC ketat

Renderer bawaan tidak perlu diubah. Event kustom (`.on("nama", ..)`) harus bernama
1–64 karakter `[A-Za-z0-9_.:-]`. Kode yang membuat pesan event sendiri harus mengirim
tepat lima field dengan `checked` `"0"`/`"1"`.

### Desktop: tidak ada navigasi keluar

`js::eval("location.href = 'https://…'")` dan `<a href="https://…">` tidak lagi
memindahkan webview. Klik tautan `http`/`https`/`mailto` dibuka di browser sistem; dari
Rust pakai `nusa::device::open_url(url)`.

### Storage hanya-baca

Bila `storage.tsv` ada tetapi tidak bisa dibaca, `storage::set` kini gagal dengan
`StorageErrorKind::Unavailable` (sebelumnya berhasil dan menimpa file). Tampilkan error
ke pengguna; file rusak yang masih bisa dibaca dicadangkan otomatis ke
`storage.tsv.corrupt-<ms>`.

## Fase P0 → Fase 1

Aplikasi yang hanya memakai `Signal`, `view!`, builder elemen, `memo`, router, dan task
umumnya **tidak perlu diubah**. Periksa poin berikut.

### Render hanya diulang bila sinyal yang dibaca berubah

Sebelumnya setiap `set`/`update` merender ulang seluruh aplikasi. Sekarang render
berlangganan pada sinyal yang dibacanya (`get`, `with`). Kode yang membaca state di luar
sinyal (mis. `Rc<RefCell<_>>` biasa, variabel global) tidak lagi ikut diperbarui:

```rust
// sebelum: bekerja karena sinyal lain memicu render semuanya
let cache = Rc::new(RefCell::new(Vec::new()));
// sesudah: simpan di Signal…
let cache = Signal::new(Vec::new());
// …atau paksa render ulang setelah mengubah state non-reaktif
nusa::mark_dirty();
```

`Signal::with_untracked` / `get_untracked` / `untrack(|| ..)` membaca tanpa berlangganan.

### `navigate()` hanya untuk runtime pemanggil

Di dalam handler, render, task, atau interval sebuah runtime, `navigate()` kini hanya
mengubah route runtime itu. Dengan satu aplikasi per halaman/jendela (kasus umum) tidak
ada perbedaan. `navigate()` di luar runtime mana pun tetap disiarkan ke semua runtime.

### Task dan interval ikut dibatalkan

`spawn` dan `interval` yang dipanggil di dalam runtime atau komponen terikat ke
owner-nya. Saat komponen di-unmount atau runtime di-dispose/di-drop, task menjadi
`TaskStatus::Aborted` dan interval berhenti. Untuk pekerjaan yang harus melewati umur
komponen, jalankan di luar runtime (sebelum `Runtime::new`/`launch`) atau simpan state
hasilnya di sinyal milik induk yang hidup lebih lama.

### Protokol patch v2

`wire::PROTOCOL_VERSION` dan `nusa.version` = 2. Aplikasi yang memakai `transcendence build web`
dan renderer bawaan tidak perlu melakukan apa pun: interpreter di-embed di crate. Renderer
sendiri yang memakai salinan `nusa.js` lama harus memperbaruinya atau menambah op:

```js
case "ib": nodes.get(id).insertBefore(nodes.get(a), nodes.get(b)); break;
```

### Variant enum baru

`Node::Component` dan `Patch::InsertBefore` ditambahkan. `match` exhaustive pada `Node`
atau `Patch` perlu arm tambahan (atau `_ => ..`).

### Fitur baru yang dianjurkan (opsional)

```rust
fn penghitung(awal: i32) -> ComponentNode {
    component(awal, |awal| {
        let n = Signal::new(awal.get());
        let dobel = computed({ let n = n.clone(); move || n.get() * 2 });
        on_mount(|| { /* DOM sudah ada */ });
        on_cleanup(|| { /* dipanggil saat unmount */ });
        move || {
            let n2 = n.clone();
            button().child(format!("{} ({})", n.get(), dobel.get()))
                .on_click(move || n2.update(|x| *x += 1))
                .into()
        }
    })
}
```

Pecah daftar besar menjadi komponen per baris (dengan `.key(..)`) agar perubahan satu
baris tidak merender ulang seluruh daftar.

---

## 0.1 → fase P0

## `storage::set` / `storage::remove` mengembalikan `Result`

Sebelumnya kegagalan menulis diabaikan diam-diam. Sekarang:

```rust
// sebelum
nusa::storage::set("tema", "gelap");

// sesudah: tangani error…
if let Err(e) = nusa::storage::set("tema", "gelap") {
    pesan.set(format!("Gagal menyimpan: {e}"));
}
// …atau abaikan secara eksplisit
let _ = nusa::storage::set("tema", "gelap");
```

Tanpa perubahan, compiler memberi peringatan `unused_must_use` (bukan error).
Bila penulisan gagal, nilai lama tetap berlaku (`get` mengembalikan nilai sebelumnya).

### Backend sendiri

```rust
impl nusa::storage::Backend for MyStore {
    fn get(&self, key: &str) -> Option<String> { /* … */ }
    fn set(&mut self, key: &str, value: &str) -> Result<(), StorageError> { /* … */ Ok(()) }
    fn remove(&mut self, key: &str) -> Result<(), StorageError> { /* … */ Ok(()) }
}
```

## `task::oneshot`: `Receiver` menghasilkan `Result<T, Canceled>`

```rust
// sebelum: let v = rx.await;
let v = rx.await?;              // atau .unwrap_or_default(), match, …
```

`Err(Canceled)` berarti `Sender` di-drop tanpa mengirim (mis. thread pekerja panic).

## `app_id` divalidasi

`app_id` harus berupa segmen `[A-Za-z0-9_-]` yang dipisah titik, diawali huruf/angka,
maks. 128 karakter (`com.contoh.aplikasi`). Aplikasi desktop dengan `app_id` tidak valid
berhenti saat start dengan pesan error; di web `mount` mengembalikan `WebError::Config`.
`app_id` yang diturunkan otomatis dari judul selalu valid.

## Atribut yang ditolak

Atribut `onclick="…"` dsb., `srcdoc`, tag `<script>`, dan `href`/`src` berskema
`javascript:` kini dibuang (dengan peringatan `diag`). Ganti dengan:

* event: `on:click={…}` di `view!` atau `.on_click(…)`;
* kode JS tepercaya: `nusa::js::eval(…)`.

## `open_url` (desktop)

Hanya `http://`, `https://`, dan `mailto:`. Skema lain (`file:`, `ms-settings:`, …)
mengembalikan `Err`.

## Web: `mount` dan `dispose` (opsional)

`nusa::launch` tetap bekerja. Untuk menyematkan aplikasi yang bisa dilepas:

```rust
let app = nusa::backend::mount(config, setup)?;   // Result<AppHandle, WebError>
// …
app.dispose();   // batalkan task/interval, lepas DOM & listener
```

## CLI

* `transcendence new` menolak nama yang bukan nama crate valid (mis. `../x`, `std`, `1app`).
* `--port` harus 1–65535.
