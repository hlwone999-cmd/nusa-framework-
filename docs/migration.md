# Panduan migrasi 0.1 → fase P0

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
