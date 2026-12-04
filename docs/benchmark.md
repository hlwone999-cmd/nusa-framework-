# Protokol benchmark

Sesuai handoff bagian 7.3. Benchmark ada di `crates/nusa-core/examples/bench.rs`.

```bash
cargo run --release -p nusa-core --example bench
```

* Profil **release** (`opt-level = "z"`, LTO, sesuai `Cargo.toml` workspace).
* Setiap skenario: 5 iterasi warm-up, lalu 40 iterasi terukur.
* Yang diukur: `Runtime::update_if_dirty()`, yaitu fungsi render + diff + pembuatan patch.
  Waktu penerapan patch di DOM/webview **tidak** termasuk.
* Dilaporkan median, p95, min, dan koefisien variasi (CV). CV di atas ~20% berarti
  mesin bising; ulangi pengukuran sebelum menarik kesimpulan.
* Bandingkan hanya hasil dari CPU, OS, versi Rust, dan profil yang sama.
* Target performa numerik dan regression budget **belum** ditetapkan (menunggu
  baseline di mesin CI yang stabil).

Skenario "reactive update 1/100/1.000 subscriber" dari handoff belum bisa diukur
karena dependency tracking per-sinyal belum ada (ADR-001, P1).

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
* `prepend` dan `hapus dari tengah` mahal karena protokol patch hanya punya `Append`
  (pindah ke akhir). Elemen setelah titik perubahan semuanya dipindah. Perbaikannya
  memerlukan patch `InsertBefore` (perubahan protokol wire, P1 — lihat known issues).
