# Panduan migrasi

* [Fase P0 → Fase 1](#fase-p0--fase-1)
* [0.1 → fase P0](#01--fase-p0)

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

`wire::PROTOCOL_VERSION` dan `nusa.version` = 2. Aplikasi yang memakai `nusa build web`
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

* `nusa new` menolak nama yang bukan nama crate valid (mis. `../x`, `std`, `1app`).
* `--port` harus 1–65535.
