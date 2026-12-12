# Protokol benchmark

Sesuai handoff bagian 7.3. Benchmark ada di `crates/transcendence-core/examples/bench.rs`.

```bash
cargo run --release -p transcendence-core --example bench
```

* Profil **release** (`opt-level = "z"`, LTO, sesuai `Cargo.toml` workspace).
* Setiap skenario: 5 iterasi warm-up, lalu 40 iterasi terukur.
* Yang diukur: `Runtime::update_if_dirty()`, yaitu fungsi render + diff + pembuatan patch.
  Waktu penerapan patch di DOM/webview **tidak** termasuk.
* Dilaporkan median, p95, min, dan koefisien variasi (CV). CV di atas ~20% berarti
  mesin bising; ulangi pengukuran sebelum menarik kesimpulan.
* Bandingkan hanya hasil dari CPU, OS, versi Rust, dan profil yang sama.

### Regression budget (TD-23 — W6, 2026-12-12)

Audit lama mencatat benchmark "bising ±25%, tanpa regression budget". Kini:

* **Budget: +25%.** Regresi = median skenario > baseline × 1,25 pada **dua
  run berturut-turut** dengan CV < 30%. Satu run saja tidak cukup (noise).
* **Baseline resmi:** [benchmark-baseline.md](benchmark-baseline.md) — disimpan
  **per lingkungan** (runner CI `ubuntu-24.04` vs mesin lain tidak boleh
  dicampur; hardware berbeda bisa 1.5× tanpa arti regresi). Pengukuran ulang
  di `d31aa4a` menunjukkan CV 1,0–17,6% (median < 10%) — budget 25% dipakai
  sebagai margin aman lintas runner CI, bukan karena noise terukur.
* **Pembanding otomatis:** `python3 scripts/bench-budget.py baseline.md
  baru.md` (exit 1 bila melewati budget; `--advisory` hanya lapor). Skenario
  di bawah resolusi timer (`0.001`) diabaikan — bandingkan lewat
  `patchcount` yang deterministik.
* **Pembaruan baseline** hanya lewat PR yang menjelaskan penyebab (perubahan
  sadar: algoritma diff baru, struktur data, protokol render). Job CI
  "Benchmark" tetap informasional (tidak memblokir): runner berubah antar
  build GitHub, jadi budget diterapkan pada perbandingan yang lingkungannya
  diketahui sama.

Skenario Fase 1:
* `ubah 1 dari 10.000 (komponen/baris)`: setiap baris adalah komponen dengan sinyalnya
  sendiri; benchmark memeriksa bahwa tepat satu patch dihasilkan.
* `sinyal → N subscriber (1.000 komp.)`: 1.000 komponen, N di antaranya membaca satu
  sinyal yang sama (skenario "reactive update" dari handoff); diperiksa N patch.

Jumlah patch per skenario daftar (deterministik, bebas noise):

```bash
cargo run --release -p transcendence-core --example patchcount
```

## Fase 4 (2026-12-06)

Fase 4 hanya mengubah tooling: CLI, macro (waktu kompilasi), dan `testing`. Render,
diff, dan executor tidak berubah, jadi `bench` tidak diukur ulang.

Ukuran showcase (web, release), dengan mesin dan toolchain yang sama:

| | `main` aceda4f | Fase 4 |
|---|---|---|
| `app_bg.wasm` | 344.184 B | 344.074 B (−110 B) |
| `app_bg.wasm` gzip -9 | — | 110.245 B |
| `nusa.js` | 8.661 B | 8.661 B |

`testing` tidak dipakai aplikasi, sehingga dibuang dari build release. Dependensi baru
(`toml`, `serde_json`, `notify`) hanya ada di `transcendence-cli`, dan biner CLI tidak ikut ke
aplikasi.

## Fase 3 (2026-12-06)

Fase 3 tidak mengubah render, diff, atau executor, jadi `bench` dan `executor` tidak
diukur ulang. Router kini men-*decode* parameter saat pencocokan (alokasi kecil per
segmen, hanya saat route berubah).

Ukuran showcase (web, release), `main` ba0483e vs Fase 3, mesin dan toolchain sama:

| | `main` ba0483e | Fase 3 |
|---|---|---|
| `app_bg.wasm` | 318.198 B | 343.606 B (+25.408 B, +8,0%) |
| `app_bg.wasm` gzip -9 | 101.762 B | 109.829 B (+8.067 B) |
| `nusa.js` | 7.396 B | 8.661 B (+1.265 B) |

Tambahan berasal dari router (query, encoding, redirect/guard/nest), kode JS capability
yang disematkan sebagai string, dan `Driver`. Showcase memakai router dan
`device::clipboard_write`; modul yang tidak dipakai sebagian dibuang oleh LTO
(known issue C22).

## Fase 2 (2026-12-06)

Fase 2 tidak mengubah render atau diff, jadi skenario `bench` tidak diukur ulang. Yang
berubah adalah executor (anggaran poll, pencatatan per poll):

```bash
cargo run --release -p transcendence-core --example executor
```

A/B di mesin yang sama, tiga pasang run berselang-seling (median / min, ms):

| Versi | 10.000 task × 11 poll |
|---|---|
| `main` 2317375 (pra-Fase 2) | 36,4–40,2 / 35,0–36,9 |
| Fase 2, peta terpisah per data task (sebelum optimasi) | 61,1–66,6 / 57,5–63,8 |
| Fase 2 akhir (satu entri per task, `VecDeque`, satu baca jam per poll) | 43,2–51,7 / 42,1–44,3 |

Selisih akhir ≈0,07 µs per poll (known issue C19). Ablasi: tanpa entri meta −10 ms,
tanpa pencatatan poll −6 ms, tanpa anggaran poll tidak berubah.

Ukuran showcase (web, release):

| | `main` 2317375 | Fase 2 |
|---|---|---|
| `app_bg.wasm` | 304.481 B | 318.198 B (+13.717 B, +4,5%) |
| `app_bg.wasm` gzip -9 | 94.477 B | 101.762 B (+7.285 B) |
| `nusa.js` | 6.676 B | 7.396 B (+720 B) |

Tambahan berasal dari `AbortController`/timeout HTTP, validasi permintaan, dan decoder
event yang ketat.

## Fase 1 (2026-12-04)

A/B berselang-seling melawan kode pra-Fase 1, tiga pasang run; lihat
[audit/baseline.md](audit/baseline.md#fase-1--2026-12-04-branch-fase1core-reaktif).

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

Jumlah patch:

| Skenario (10.000 baris kecuali disebut) | Patch pra-Fase 1 | Patch Fase 1 | Append/InsertBefore pra → Fase 1 |
|---|---|---|---|
| append 1 | 7 | 7 | 3 → 3 |
| prepend 1 | 10.007 | 7 | 10.003 → 3 |
| sisip 1 di tengah | 5.007 | 7 | 5.003 → 3 |
| hapus 1 dari tengah | 1 | 1 | 0 → 0 |
| tukar 2 baris | 9.990 | 2 | 9.990 → 2 |
| balik urutan 1.000 | 1.000 | 999 | 1.000 → 999 |

Waktu penerapan patch di browser tidak diukur di sini; pengurangan `Append` ke
`InsertBefore` mengurangi operasi DOM, bukan waktu diff Rust (known issue C14).

## Pra-Fase 1 (2026-12-04)

Angka lengkap dua run ada di [audit/baseline.md](audit/baseline.md#pra-fase-1--2026-12-04-commit-e9e709e).
Ringkasnya (median, rentang dua run): ubah 1 dari 10.000 tanpa memo 17,0–22,8 ms, dengan
memo 5,1–7,4 ms, append 14,3–14,9 ms, prepend 17,3–18,1 ms, hapus tengah 17,0–22,6 ms.
Angka ini yang dipakai di [known-issues.md](known-issues.md).

## Setelah P0 VDOM (deteksi key ganda + hasher FNV)

Lihat riwayat git untuk angka lengkap; ringkasnya pada mesin yang sama: ubah 1 dari
10.000 tanpa memo 18,5 ms, dengan memo 4,7 ms, append 13,9 ms, prepend 19,1 ms (median).
Versi pertama pemeriksaan key ganda memakai HashSet penuh setiap pembaruan dan sempat
menaikkan median memo menjadi 13,0 ms; sudah diperbaiki sebelum merge.

## Baseline 2026-12-04

    Lingkungan: linux x86_64 | profil: release
    Warm-up 5, iterasi terukur 40. Satuan: milidetik.

Mesin: Intel(R) Xeon(R) Processor @ 2.30GHz, 4 core, VM bersama. rustc 1.97.0 (2d8144b78 2026-07-07).

| Skenario                               |    median |       p95 |       min |     CV |
|----------------------------------------|-----------|-----------|-----------|--------|
| render awal 100 baris                  |     0.041 |     0.057 |     0.039 |  13.6% |
| render awal 1000 baris                 |     0.870 |     1.317 |     0.791 |  30.8% |
| render awal 10000 baris                |     8.376 |    12.020 |     7.890 |  15.3% |
| ubah 1 dari 10.000 (tanpa memo)        |    23.230 |    31.650 |    16.085 |  20.0% |
| ubah 1 dari 10.000 (dengan memo)       |     4.880 |     8.423 |     2.817 |  33.4% |
| append 1 ke 10.000                     |    13.392 |    14.785 |    12.275 |   4.7% |
| prepend 1 ke 10.000                    |    19.569 |    22.120 |    17.376 |   7.0% |
| hapus 1 dari tengah 10.000             |    17.027 |    19.159 |    15.292 |   7.7% |
| tukar 2 baris dari 10.000              |    21.620 |    30.865 |    18.089 |  15.6% |
| balik urutan 1.000                     |     1.299 |     1.412 |     0.836 |  20.0% |

### Catatan

* README versi 0.1 menyebut 11,6 ms → 3,2 ms untuk "ubah 1 dari 10.000". Angka itu
  berasal dari benchmark lama dengan data string dan tanpa warm-up/statistik, sehingga
  **tidak dapat dibandingkan** dengan tabel di atas. Gunakan tabel ini sebagai baseline.
* (Pra-Fase 1) `prepend` dan `hapus dari tengah` mahal di sisi DOM karena protokol v1
  hanya punya `Append`. Diselesaikan di Fase 1 dengan `InsertBefore` (ADR-012).
