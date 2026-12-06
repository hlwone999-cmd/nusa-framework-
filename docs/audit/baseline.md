# Baseline audit

Dokumen ini mencatat keadaan proyek yang terverifikasi pada titik tertentu. Bagian terbaru
di atas; bagian lama dipertahankan sebagai riwayat.

## Fase 4 — 2026-12-06 (branch `fase4/dx-tooling`)

Hasil terverifikasi di container Linux (rustc 1.97.0):

| Pemeriksaan | Hasil |
|---|---|
| `cargo test --workspace` | 204 lulus: core 128, CLI 26, native 23, macro 5, `view` 4, `compile_fail` 1 (12 kasus), doc-test 2 + 15 |
| `cargo fmt --all --check` | lulus |
| `cargo clippy --workspace --all-targets -D warnings` | lulus |
| `cargo clippy -p nusa-native --no-default-features` | lulus |
| `cargo clippy -p nusa-web -p showcase --target wasm32-unknown-unknown` | lulus |
| `cargo check -p showcase --target x86_64-pc-windows-gnu` | lulus |
| `cargo doc --workspace --no-deps` | tanpa peringatan dari kode Nusa (sisa: tabrakan nama `nusa` lib/bin) |
| E2E web | 6/6 (termasuk `nusa serve` dan `nusa dev web` sungguhan pada proyek `nusa new`) |
| E2E desktop | 6/6 |
| `nusa doctor` | 0 gagal, 3 peringatan (xdg-open, Android SDK/NDK) |

Temuan baseline yang ditutup, dengan bukti regresinya:

| Temuan | Bukti |
|---|---|
| `nusa foo`/`nusa build`/flag salah keluar dengan kode 0 | `tests::usage_errors_exit_with_code_2`, 14 kasus |
| `name = 'kutip'` ditolak dan `namespace-x` dibaca sebagai nama paket | `project::tests::manifests_are_parsed_as_toml` |
| `cargo metadata` diurai dengan `split` | `metadata_json_handles_windows_paths` |
| polling 300 ms | `watch::tests` menguji backend notify dan polling, dan lulus di Linux/Windows/macOS CI |
| `wasm-bindgen` tidak cocok tidak terdeteksi | `wasm_bindgen_versions_must_match` dan pemeriksaan sebelum `build web` |
| template tanpa tes | CI menjalankan `nusa new` → `nusa test` → `nusa build web`, plus E2E |
| `view!` tanpa compile-fail | 12 kasus `trybuild`; dengan macro lama, 8 dari 12 berbeda dan `duplicate_attr` terkompilasi diam-diam |
| `TestApp` tanpa selektor bertingkat, assertion, dan timer | `tests_phase4` (9) dan `testing::tests` (2) |

## Pra-Fase 4 — 2026-12-06 (commit aceda4f)

Titik awal Fase 4 (DX/tooling) = Fase 3 + review pra-Fase 4 di `main`: 165 tes lulus,
CI 47606784932 lulus 5/5, E2E web 4/4, E2E desktop 6/6.

Cakupan menurut handoff §9: CLI hardening, diagnostik, utilitas testing, dokumentasi,
template (§3.8, §3.9, "Developer experience requirements"). Temuan awal (diuji langsung
dengan `target/debug/nusa`):

* **CLI — argumen**: perintah tak dikenal (`nusa foo`), perintah tak lengkap
  (`nusa build`), dan `--version` hanya mencetak bantuan dengan **kode keluar 0**;
  flag tak dikenal dan flag tanpa nilai (`-p` di akhir) diabaikan diam-diam.
* **CLI — Cargo.toml dibaca per baris**: `name = 'kutip'` (string TOML kutip tunggal yang
  sah) ditolak sebagai `"'kutip'"`; kunci lain yang diawali `name` (mis. `namespace-x`)
  dibaca sebagai nama paket; root workspace tanpa `[package]` tidak bisa dipakai.
  `cargo metadata` diurai dengan `split` string (rusak pada path Windows yang di-escape).
* **CLI — watcher**: polling seluruh pohon tiap 300 ms (tanpa notifikasi filesystem).
* **CLI — DX**: tidak ada `doctor`/`info`/`test`/`clean`; ketidakcocokan versi
  `wasm-bindgen` CLI vs crate (penyebab umum gagal build web) tidak dideteksi; template
  `nusa new` tanpa tes dan tanpa `view!`; MIME `serve` tanpa font, gambar modern
  (`webp`/`avif`), `txt`, dan source map.
* **Macro `view!`**: tidak ada compile-fail test; pesan error hanya diperiksa manual;
  grammar tidak terdokumentasi.
* **Testing**: `TestApp` hanya selektor sederhana, tanpa assertion dengan konteks HTML,
  dan interval tidak pernah berjalan di dalamnya (tidak ada penjadwal timer).

## Review pra-Fase 4 — 2026-12-06 (branch `fase3/pra-fase4`)

Titik awal: `main` 0eda40f (Fase 3, CI 47605596736 lulus 5/5).

| Temuan / pemeriksaan | Hasil |
|---|---|
| Clock web memakai `Date.now()` (jam dinding) | Diganti `performance.now()`; `now_ms` monoton per thread, `NaN`/`±∞` diabaikan |
| Regression test clock | 3 tes unit (2 gagal di kode lama: urutan jam mundur, umur task −990 ms) + E2E Chromium dengan `Date.now` melompat 60 dtk per panggilan (gagal di kode lama: "memblokir thread UI 60001 ms") |
| Audit breaking change | Ditambahkan ke CHANGELOG/migrasi: varian enum baru (`Patch::Go`, `Violation::UnsafeStyle`), `nusa::device` sebagai re-export. ADR-010 dan ADR-013 diperbarui. `render_page` dikunci tes byte-identik; wire `nav`/`go` sudah dikunci tes |
| Sinkronisasi dokumen | known-issues (C23, backlog B1–B7), api-status (`clock`, `UnsafeStyle`, `update_before_ready`), README |

| Target | Fase 3 | Pra-Fase 4 |
|---|---|---|
| nusa-core (unit) | 113 | 117 |
| Lainnya (native 23, cli 5, view 4, doc 2 + 14) | 48 | 48 |
| **Total** | **161** | **165 lulus, 0 gagal** |

E2E web 4/4, E2E desktop 6/6.

## Fase 3 — 2026-12-06 (branch `fase3/renderer-routing`)

| Target | Pra-Fase 3 | Fase 3 |
|---|---|---|
| nusa-core (unit) | 86 | 113 (+27 di `tests_phase3.rs`) |
| nusa-native (unit) | 23 | 23 |
| nusa-cli | 5 | 5 |
| nusa (tests/view.rs) | 4 | 4 |
| Doc-test nusa / nusa_core | 2 / 11 | 2 / 14 |
| Doc-test nusa_macros | 0 (1 ignored) | 0 (1 ignored) |
| **Total** | **131** | **161 lulus, 0 gagal** |

Tes baru per area: router 10, SSR 3, kontrak renderer (`TestApp`, `Driver`) 10,
capability 4; doc-test `testing`, `router`, `device`/`ssr`. Dua tes lama diubah karena
`Patch::Navigate` mendapat field `replace`.

* `cargo fmt --check`: bersih. `clippy -D warnings`: bersih untuk workspace,
  `nusa-native --no-default-features`, dan wasm32 (`nusa`, `nusa-core`, `nusa-web`,
  fixture). `cargo check -p nusa-native --target x86_64-pc-windows-gnu`: bersih.
  `cargo doc -p nusa-core`: tidak ada peringatan baru.
* E2E web (Chromium) 3/3: riwayat router (back/forward tombol aplikasi dan browser,
  redirect *replace*, URL diketik langsung dengan `%2F` dan `+`), capability dengan
  izin diberi (`Granted`, lokasi -6.2,106.8), tidak diberi (`Prompt` →
  `PermissionDenied`), dan API dihapus (`Unsupported`).
* E2E desktop (Xvfb + WebKitGTK) 6/6: urutan riwayat router identik dengan web
  (`root|r:satu dua:a b|r:baru:-|r:satu dua:a b|r:baru:-|r:satu dua:a b|root`).
* Regresi dibuktikan: redirect dengan `navigate` alih-alih `replace` membuat 3 tes gagal
  (`redirects_replace_history…`, `guards_block_or_allow…`,
  `test_app_history_matches…`: entri `/lama` tertinggal di riwayat); tes SSR `render_route` dengan komponen
  menghasilkan route bawaan thread pada kode lama; tes `on_mount_waits_for_ready…`
  gagal sebelum `Runtime::update_before_ready`; tes riwayat `TestApp` gagal sebelum
  normalisasi encoding (`/item/satu dua` vs `/item/satu%20dua`).
* Ukuran: [benchmark.md](../benchmark.md#fase-3-2026-12-06).

## Pra-Fase 3 — 2026-12-06 (commit ba0483e)

Titik awal Fase 3 (renderer/routing) = Fase 2 di `main`: 131 tes lulus, CI 47601091063
lulus 5/5, E2E web 2/2, E2E desktop lulus.

Cakupan Fase 3 menurut handoff §9: kontrak renderer web/native, router, keamanan SSR,
dan capability platform. Temuan awal (dari pembacaan kode):

* **Router**:
  * parameter tidak di-*decode* (`/user/Budi%20S` → `"Budi%20S"`); query string
    hanya dibuang saat pencocokan dan tidak bisa dibaca;
  * `/a/` dan `/a` cocok dengan pola yang sama, tetapi `link` menganggapnya
    berbeda (kelas `aktif`);
  * tidak ada redirect, guard, nested route, atau layout;
  * desktop: tidak ada riwayat sama sekali (`back()` tidak tersedia, P1/P3).
* **SSR**: teks dan atribut di-escape; tag dan atribut divalidasi (P0). Namun CSS
  `render_page` berupa `&str` biasa, sehingga status tepercayanya tidak terlihat di
  tipe. Nilai atribut `style` tidak diperiksa, metadata halaman (`<meta>`, `lang`)
  tidak bisa diatur, dan tidak ada cara merender aplikasi pada route tertentu untuk
  halaman statis.
* **Renderer**: web dan native menduplikasi alur mount → patch → event →
  `after_apply`, tanpa kontrak bersama (ADR-005 Proposed). Uji integrasi aplikasi
  utuh hanya mungkin lewat browser atau webview.
* **Capability**: fungsi `device::*` mengembalikan `Result<_, String>`. Izin ditolak,
  API tidak tersedia, dan kegagalan platform tidak bisa dibedakan; tidak ada
  pemeriksaan capability atau state izin (ADR-008 Proposed).

## Fase 2 — 2026-12-06 (branch `fase2/async-platform`)

| Target | Pra-Fase 2 | Fase 2 |
|---|---|---|
| nusa-core (unit) | 75 | 86 |
| nusa-native (unit) | 8 | 23 (18 tanpa fitur `http`) |
| nusa-cli | 5 | 5 |
| nusa (tests/view.rs) | 4 | 4 |
| Doc-test nusa / nusa_core | 2 / 11 | 2 / 11 |
| Doc-test nusa_macros | 0 (1 ignored) | 0 (1 ignored) |
| **Total** | **105** | **131 lulus, 0 gagal** |

* `cargo fmt --check`: bersih. `clippy -D warnings`: bersih untuk workspace (native),
  `nusa-native --no-default-features`, dan `nusa-web` + fixture (wasm32).
  `cargo check -p nusa-native --target x86_64-pc-windows-gnu`: bersih.
* E2E web (Chromium) 2/2: termasuk HTTP (sukses, timeout 150 ms, `TooLarge` dengan dan
  tanpa `content-length`, `file:` ditolak, abort saat unmount) dan kuota `localStorage`.
* E2E desktop (Xvfb + WebKitGTK), 3 run berturut-turut lulus:
  * 21 interval → 1 thread `nusa-timer`;
  * navigasi, iframe, dan popup ke server lokal: 0 permintaan;
  * tautan eksternal sampai ke `xdg-open`;
  * keluar 0,02 dtk.
* Regresi dibuktikan: tanpa kunci navigasi, E2E desktop gagal (server menerima `/nav`).
  Tes storage dan IPC gagal di kode lama karena perilaku yang diuji belum ada.
* Benchmark executor dan ukuran: [benchmark.md](../benchmark.md#fase-2-2026-12-06).

## Pra-Fase 2 — 2026-12-06 (commit 2317375)

Titik awal Fase 2 (async/platform bridge) = Fase 1 + perbaikan review (P0-01, P0-02).

| Target | Lulus |
|---|---|
| nusa-core (unit) | 75 |
| nusa-native (unit) | 8 |
| nusa-cli | 5 |
| nusa (tests/view.rs) | 4 |
| Doc-test nusa / nusa_core | 2 / 11 |
| Doc-test nusa_macros | 0 (1 ignored) |
| **Total** | **105 lulus, 0 gagal** |

CI run 47592711665: 5/5 lulus. E2E web 2/2, E2E desktop lulus.

Cakupan Fase 2 menurut handoff §9: task handle/cancel, pembersihan timer,
keandalan HTTP/storage, validasi IPC. Temuan awal sebelum implementasi:

* `task::run_ready` berputar sampai antrean kosong: task yang membangunkan dirinya
  sendiri setiap poll membuat thread UI tidak pernah kembali (starvation).
* Desktop: satu thread tidur per interval (P7); tick menumpuk bila UI lambat.
* HTTP: tanpa timeout per permintaan, tanpa batas ukuran yang bisa diatur, error
  berupa `String`; web tidak memakai `AbortController` (C16).
* Storage desktop: bila `storage.tsv` gagal dibaca (mis. UTF-8 rusak), data dianggap
  kosong dan `set()` berikutnya **menimpa file asli**; baris rusak dibuang diam-diam;
  tidak ada `fsync` sebelum rename.
* IPC desktop: pesan tidak dibatasi ukurannya, format longgar, tidak ada pemeriksaan
  asal; webview boleh bernavigasi ke situs luar yang lalu mendapat akses `ipc`.
  Diukur di WebKitGTK: URI request IPC dan navigasi awal halaman `with_html` =
  `about:blank`.

## Fase 1 — 2026-12-04 (branch `fase1/core-reaktif`)

```
rustc 1.97.0 (2d8144b78 2026-07-07) · Linux x86_64 · Intel Xeon @ 2.30GHz, 4 core (VM bersama)
```

### Tes (`cargo test --workspace`)

| Target | Pra-Fase 1 | Fase 1 |
|---|---|---|
| nusa-core (unit) | 42 | 70 (+28 di `tests_phase1.rs`) |
| nusa-cli (unit) | 5 | 5 |
| nusa-native (unit) | 4 | 4 |
| nusa (tests/view.rs) | 4 | 4 |
| Doc-test nusa | 2 | 2 |
| Doc-test nusa_core | 6 | 10 |
| Doc-test nusa_macros | 0 (1 ignored) | 0 (1 ignored) |
| **Total** | **63** | **95 lulus, 0 gagal** |

Satu tes lama (`keyed_list_reorders_without_recreating`) diubah ekspektasinya: urutan
`[a,b,c] → [c,a]` kini menghasilkan satu `InsertBefore`, bukan dua `Append`.

Di luar `cargo test`:
* `cargo fmt --check`, `cargo clippy --workspace --all-targets -D warnings`, dan clippy
  wasm32 untuk `nusa-web`, `showcase`, `nusa-e2e-lifecycle`: bersih.
* `cargo check` untuk `x86_64-pc-windows-gnu` dan `wasm32-unknown-unknown`: OK.
* E2E web `tests/e2e/web.mjs` (Chromium): 2/2 lulus. Skenario lifecycle kini juga
  menguji daftar komponen ber-key (balik, prepend, hapus tengah lewat op `ib`, state dan
  node DOM bertahan, `on_mount` sekali per baris).
* E2E desktop `tests/e2e/desktop-close.py` (Xvfb): lulus, proses keluar 0,02 dtk.

### Benchmark: A/B berselang-seling

Karena noise VM (±25%), kode pra-Fase 1 (worktree commit a72419c) dan Fase 1 dijalankan
bergantian tiga kali dalam satu sesi (pra, baru, pra, baru, pra, baru). Angka = rentang
median dari tiga run.

| Skenario | pra-Fase 1 (ms) | Fase 1 (ms) |
|---|---|---|
| render awal 100 baris | 0,048–0,049 | 0,051–0,071 |
| render awal 1000 baris | 0,840–0,928 | 0,765–1,046 |
| render awal 10000 baris | 8,283–10,506 | 7,530–10,120 |
| ubah 1 dari 10.000 (tanpa memo) | 20,285–30,372 | 21,914–26,180 |
| ubah 1 dari 10.000 (dengan memo) | 8,396–9,507 | 3,075–4,166 |
| append 1 ke 10.000 | 21,894–33,149 | 17,532–27,399 |
| prepend 1 ke 10.000 | 21,087–33,116 | 22,836–27,978 |
| hapus 1 dari tengah 10.000 | 25,041–34,140 | 21,895–27,567 |
| tukar 2 baris dari 10.000 | 26,028–29,272 | 26,798–29,353 |
| balik urutan 1.000 | 1,200–1,222 | 0,996–1,935 |
| ubah 1 dari 10.000 (komponen/baris) | — | 0,001–0,002 |
| sinyal → 1 subscriber (1.000 komp.) | — | 0,000–0,001 |
| sinyal → 100 subscriber (1.000 komp.) | — | 0,039–0,064 |
| sinyal → 1000 subscriber (1.000 komp.) | — | 0,443–0,591 |

Pembacaan:
* Skenario render akar (render awal, ubah tanpa memo, append, prepend, hapus, tukar)
  tumpang-tindih dengan rentang pra-Fase 1: **tidak ada regresi yang terukur** dan tidak
  ada percepatan bermakna, karena waktunya didominasi render 10.000 baris dari akar.
  Render awal 100 baris sedikit lebih tinggi (+0,003–0,02 ms), sesuai biaya tetap owner
  dan observer root.
* `dengan memo` konsisten lebih cepat di ketiga pasang (8,4–9,5 → 3,1–4,2 ms). Penyebab
  pastinya belum diprofil; dugaan: model scope/epoch P0 yang dihapus.
* Jalur baru: komponen per baris memperbarui 1 dari 10.000 dalam ≈ 0,001–0,002 ms
  (1 patch, diverifikasi `assert`), lebih dari 10.000× lebih cepat dari render akar.

### Jumlah patch (`examples/patchcount.rs`, deterministik)

| Skenario (10.000 baris kecuali disebut) | Patch pra-Fase 1 | Patch Fase 1 | Append/InsertBefore pra → Fase 1 |
|---|---|---|---|
| append 1 | 7 | 7 | 3 → 3 |
| prepend 1 | 10.007 | 7 | 10.003 → 3 |
| sisip 1 di tengah | 5.007 | 7 | 5.003 → 3 |
| hapus 1 dari tengah | 1 | 1 | 0 → 0 |
| tukar 2 baris | 9.990 | 2 | 9.990 → 2 |
| balik urutan 1.000 | 1.000 | 999 | 1.000 → 999 |

## Pra-Fase 1 — 2026-12-04 (commit e9e709e)

```
rustc 1.97.0 (2d8144b78 2026-07-07) · Linux x86_64 · Intel Xeon @ 2.30GHz, 4 core (VM bersama)
```

### Tes (`cargo test --workspace`)

| Target | Lulus |
|---|---|
| nusa-core (unit) | 42 |
| nusa-cli (unit) | 5 |
| nusa-native (unit) | 4 |
| nusa (tests/view.rs) | 4 |
| Doc-test nusa | 2 |
| Doc-test nusa_core | 6 |
| Doc-test nusa_macros | 0 (1 ignored) |
| **Total** | **63 lulus, 0 gagal** |

Ditambah uji E2E di luar `cargo test`: `tests/e2e/web.mjs` (2 skenario, Chromium) dan
`tests/e2e/desktop-close.py` (1 skenario, Xvfb). CI GitHub run 47318511044: kelima job
lulus (Linux, Web, Windows, macOS, benchmark).

> Catatan sinkronisasi: bagian "Fase 0" di bawah mencatat keadaan **sebelum** P0
> (16 tes unit nusa-core, total 28 termasuk doc-test). Pekerjaan P0 menambah 35 tes.
> Angka yang berlaku untuk source pra-Fase 1 adalah tabel di atas (63).

### Benchmark (`cargo run --release -p nusa-core --example bench`)

Dua run berturut-turut pada mesin yang sama, untuk menunjukkan noise VM:

| Skenario | median run 1 (ms) | median run 2 (ms) |
|---|---|---|
| render awal 100 baris | 0.049 | 0.048 |
| render awal 1000 baris | 0.800 | 0.859 |
| render awal 10000 baris | 8.334 | 7.812 |
| ubah 1 dari 10.000 (tanpa memo) | 22.823 | 17.023 |
| ubah 1 dari 10.000 (dengan memo) | 7.354 | 5.088 |
| append 1 ke 10.000 | 14.287 | 14.865 |
| prepend 1 ke 10.000 | 17.315 | 18.148 |
| hapus 1 dari tengah 10.000 | 22.642 | 16.966 |
| tukar 2 baris dari 10.000 | 23.771 | 17.980 |
| balik urutan 1.000 | 0.955 | 0.947 |

Selisih antar-run hingga ±25% pada skenario "ubah 1 dari 10.000", jadi perbandingan
sebelum/sesudah Fase 1 memakai beberapa run dan melihat rentang, bukan satu angka.

### Cross-target
wasm32 OK · x86_64-pc-windows-gnu OK (CI: test + build release di windows-latest) ·
macOS build OK di CI · Android tanpa fitur http: `cargo check` OK; dengan http: gagal
(clang NDK) · iOS: tidak diverifikasi.

---

## Fase 0 — audit awal 2026-12-04

```
rustc 1.97.0 (2d8144b78 2026-07-07)
cargo 1.97.0 (c980f4866 2026-06-30)
Linux 6.18.44-fc-v1252 x86_64
CPU: Intel(R) Xeon(R) Processor @ 2.30GHz (4 core)
```

## cargo check --workspace
```
    Checking counter v0.1.0 (/home/user/nusa/examples/counter)
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 28.90s
```

## cargo test --workspace
```
     Running unittests src/main.rs (target/debug/deps/counter-26a0cbddca5f639f)
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
     Running unittests src/lib.rs (target/debug/deps/nusa-b846aa14f5cbf5b7)
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
     Running tests/view.rs (target/debug/deps/view-77354be628c034d2)
test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
     Running unittests src/main.rs (target/debug/deps/nusa-1f05cbc14d1a583c)
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
     Running unittests src/lib.rs (target/debug/deps/nusa_core-6b3f6fa6ad719512)
test result: ok. 16 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.18s
     Running unittests src/lib.rs (target/debug/deps/nusa_macros-d9bcfb21887d5cf8)
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
     Running unittests src/lib.rs (target/debug/deps/nusa_native-cbf2c1366a8e9fd3)
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
     Running unittests src/lib.rs (target/debug/deps/nusa_web-6bc1c9a9dba33f44)
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
     Running unittests src/main.rs (target/debug/deps/showcase-1782f7114c20c7fd)
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
     Running unittests src/main.rs (target/debug/deps/todo-d3fed608630880ed)
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
   Doc-tests nusa
test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.80s
   Doc-tests nusa_core
test result: ok. 6 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.41s
   Doc-tests nusa_macros
test result: ok. 0 passed; 0 failed; 1 ignored; 0 measured; 0 filtered out; finished in 0.00s
   Doc-tests nusa_native
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
   Doc-tests nusa_web
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
```

## Cross-target checks
```
wasm32-unknown-unknown       OK
x86_64-pc-windows-gnu        OK
aarch64-linux-android        GAGAL
aarch64-linux-android (tanpa http) OK
```
