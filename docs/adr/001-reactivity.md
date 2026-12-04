# ADR-001: Model reaktivitas

Status: **Superseded** oleh [ADR-011](011-fine-grained-reactivity.md) (Fase 1: opsi 3
diimplementasikan; model scope + epoch P0 di bawah diganti grafik reaktif). Dipertahankan
sebagai riwayat.

## Konteks
`Signal<T>` = `Rc<RefCell<T>>`; perubahan menyalakan satu flag `DIRTY` thread-local.
Dua runtime di thread yang sama saling memicu render ulang (handoff 3.1, P0).

## Keputusan P0 (diterapkan)
* Setiap `Runtime` memiliki *scope* dengan flag dirty sendiri. Sinyal yang dibuat di
  dalam scope (fungsi setup yang dijalankan lewat `Runtime::with_setup`, atau di dalam
  render) terikat ke runtime itu dan hanya menandai runtime itu.
* Sinyal yang dibuat di luar scope mana pun ("detached") menaikkan *epoch* global
  thread; setiap runtime merender ulang bila epoch berubah. Ini menjaga kompatibilitas
  untuk kode/tes yang membuat sinyal sebelum `Runtime::new`.
* Aturan borrow: membaca dengan `with` lalu mengubah sinyal yang sama di dalam closure
  itu adalah kesalahan program dan menghasilkan panic dengan pesan yang menjelaskan
  penyebabnya. `try_set`/`try_update` tersedia untuk kode yang ingin menanganinya.

## Opsi P1 (perlu keputusan)
1. **Subscriber graph ala SolidJS**: `signal`/`computed`/`effect`/`batch`, render
   per-komponen. Paling efisien, perubahan API terbesar.
2. **Tetap VDOM + render dari akar, tambah `computed`/`effect`/`batch`** sebagai utilitas
   di atas model sekarang. Perubahan kecil, performa bergantung `memo`.
3. Hibrida: komponen dengan scope sendiri yang hanya dirender ulang bila sinyal yang
   dibacanya berubah (dependency tracking per komponen, diff tetap VDOM).

Rekomendasi: opsi 3. Mempertahankan `view!`, patch protocol, dan memo (sesuai bagian 16
handoff) sambil memberi update granular per komponen.

## Implementasi lifecycle web (P0)

* `nusa_web::mount(config, setup) -> Result<AppHandle, WebError>`; `launch` memakai
  `mount` dan melaporkan kegagalan ke `console.error` tanpa panic.
* `AppHandle::dispose()` membatalkan task dan interval, melepas pendengar DOM dan
  closure, menghapus DOM serta `<style>` milik aplikasi, dan menghapus `window.nusa`
  sehingga `mount` bisa dipanggil lagi. Hanya satu aplikasi per halaman
  (`WebError::AlreadyMounted`).
* Diuji di Chromium: `tests/e2e/web.mjs` + fixture `tests/e2e/lifecycle`.
