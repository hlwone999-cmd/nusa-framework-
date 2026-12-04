# Baseline audit

Dokumen ini mencatat keadaan proyek yang terverifikasi pada titik tertentu. Bagian terbaru
di atas; bagian lama dipertahankan sebagai riwayat.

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
