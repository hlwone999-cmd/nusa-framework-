# Menguji aplikasi Nusa

| Lapisan | Alat | Menguji |
|---|---|---|
| Logika & state | `#[test]` biasa | fungsi murni, `Signal`, `computed` |
| Aplikasi utuh tanpa browser | `transcendence::testing::TestApp` | render, event, router, lifecycle, interval, `js::eval` |
| Pesan error `view!` | `trybuild` (lihat `crates/transcendence/tests/ui`) | diagnostik kompilasi |
| Browser/webview sungguhan | E2E (`tests/e2e`) | CSS, layout, Web API, platform |
| Kebijakan resource/CSP | `tests_phase2_css.rs`, `tests/e2e/phase2-resources.mjs` | CSS `url()`/`@import`/`image-set`/`@font-face`, allowlist, CSP, request eksternal diblokir |

Jalankan dengan `transcendence test` (atau `cargo test`). Proyek dari `transcendence new` sudah berisi
satu tes `TestApp`.

## `TestApp`

`TestApp` memasang aplikasi ke renderer DOM di memori. Renderer ini memenuhi kontrak
yang sama dengan renderer web dan desktop (ADR-005).

```rust
use transcendence::prelude::*;
use transcendence::testing::TestApp;

fn app() -> impl FnMut() -> Node { /* sama dengan yang diberikan ke transcendence::launch */ }

#[test]
fn tombol_menambah() {
    let t = TestApp::new(app);
    t.click("#tambah").unwrap();          // Err(TestError) bila elemen/pendengar tidak ada
    t.assert_text("#hitungan", "Diklik 1 kali");
}
```

### Aksi

`click`, `input(sel, nilai)`, `check(sel, bool)`, `key(sel, "Enter")`, dan
`dispatch(sel, Event)`.

* Event menggelembung ke induk yang punya pendengar, seperti di DOM.
* Setiap aksi diakhiri `settle()`: task siap, pesan halaman, render, dan `on_mount` diproses sampai tidak ada pekerjaan.

Navigasi:

* `navigate(route)`, `back()`, `forward()`;
* `route()` dan `history()` untuk membaca keadaannya.

`js::eval` tidak punya browser untuk menjalankan kode. Jawabannya ditentukan dengan
`on_eval(|kode| Ok(..))`, dan kode yang dikirim bisa dibaca kembali dengan `evals()`.

### Membaca

| Metode | Hasil |
|---|---|
| `html()` | HTML seluruh aplikasi |
| `html_of(sel)` | HTML elemen pertama yang cocok |
| `text(sel)` | `textContent` elemen pertama |
| `texts(sel)` | `textContent` semua elemen yang cocok |
| `attr(sel, nama)` | nilai atribut elemen pertama |
| `exists(sel)` | ada elemen yang cocok |
| `count(sel)` | jumlah elemen yang cocok |

### Selektor

| Bentuk | Contoh |
|---|---|
| tag, semua | `li`, `*` |
| id, kelas | `#simpan`, `.aktif` |
| atribut | `[disabled]`, `[type=submit]`, `[title="a b"]`, `[data-x='1']` |
| gabungan | `button.utama[type=submit]` |
| keturunan | `ul li` |
| anak langsung | `ul.menu > li` |

Pseudo-class (`:hover`, `:nth-child`) dan daftar (`a, b`) tidak didukung. Selektor
yang tidak valid membuat tes **panic** dengan pesan `selektor "..." tidak valid`,
agar salah ketik tidak lolos sebagai "tidak ditemukan".

### Assertion

Setiap assertion panic dengan selektor, nilai yang diharapkan dan yang sebenarnya,
dan HTML aplikasi (dipotong di 4.000 byte). Lokasi yang dilaporkan adalah baris di
tes Anda (`#[track_caller]`).

| Assertion | Memeriksa |
|---|---|
| `assert_text(sel, "teks")` | `textContent` elemen pertama |
| `assert_attr(sel, "nama", Some("nilai"))` | nilai atribut; `None` = atribut tidak ada |
| `assert_exists(sel)` | ada elemen yang cocok |
| `assert_missing(sel)` | tidak ada elemen yang cocok |
| `assert_count(sel, n)` | jumlah elemen yang cocok |

```
teks "#hitungan" salah
  diharapkan: "Diklik 2 kali"
  sebenarnya: "Diklik 1 kali"
  HTML: <main><h1>Halo</h1><p id="hitungan">Diklik 1 kali</p>...
```

### Waktu: `advance`

Di dalam `TestApp`, `interval` memakai jam palsu yang hanya maju lewat `advance(ms)`.
Karena itu tes tidak perlu `sleep` dan hasilnya selalu sama.

```rust
let t = TestApp::new(|| {
    let detik = Signal::new(0);
    let d = detik.clone();
    interval(1000, move || d.update(|x| *x += 1));
    move || p().child(detik.get()).into()
});
t.advance(2500);          // tick di 1000 dan 2000
t.assert_text("p", "2");
assert_eq!(t.now(), 2500);
assert_eq!(t.active_intervals(), 1);
```

* Interval yang jatuh tempo dijalankan berurutan menurut waktunya, lalu menurut urutan pembuatan. Setiap tick diikuti `settle()`.
* Interval yang dibuat di handler mulai dihitung dari `now()` saat itu.
* Interval milik komponen berhenti saat komponen dilepas. Periksa dengan `active_intervals()`.
* Pakai satu `TestApp` aktif per tes. Jam palsu terpasang per thread, dan aplikasi yang dibuat belakangan mengambil alih interval baru.

### Cleanup

`dispose()` melepas aplikasi:

* `on_cleanup`/`on_unmount` dipanggil;
* task dan interval dibatalkan;
* DOM dikosongkan.

Cleanup per komponen diuji dengan cara yang sama: sembunyikan komponen lewat state,
lalu periksa efeknya. Contoh lengkapnya ada di
`crates/transcendence-core/src/tests_phase4.rs` (`unmounting_a_component_runs_cleanup_and_stops_its_interval`).

### Batasan

* Tidak ada CSS, layout, fokus, atau perilaku bawaan browser (submit form, scroll). Hal-hal ini perlu diuji dengan E2E.
* `task::sleep` dan HTTP tidak dipalsukan: task yang menunggu timer platform atau jaringan tidak ditunggu oleh `settle`.
