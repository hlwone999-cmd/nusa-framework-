# Benchmark baseline — snapshot terverifikasi

Baseline ini adalah acuan **regression budget** (lihat [benchmark.md](benchmark.md)).
Aturan pakai:

1. Bandingkan **hanya** hasil dari lingkungan yang sama (CPU, OS, versi Rust,
   profil build). Baseline CI (runner GitHub `ubuntu-24.04`) dan baseline
   mesin lain **tidak boleh dibandingkan satu sama lain** — perbedaan hardware
   bisa 1.5× tanpa arti regresi.
2. Regresi = median skenario **> baseline × 1,25** pada **2 run berturut-turut**
   dengan CV < 30%. Satu run saja tidak cukup (noise).
3. Pembanding otomatis: `python3 scripts/bench-budget.py <baseline.md> <baru.md>`
   (exit 1 bila melewati budget; `--advisory` hanya melaporkan).
4. Baseline diperbarui hanya lewat PR yang menjelaskan penyebab (perubahan
   sadar: algoritma diff baru, struktur data, dsb.).

## Baseline CI — runner GitHub `ubuntu-24.04`

- Commit: `d31aa4a` (main, merge source PR #19, 2026-12-12)
- Job CI: "Benchmark (informasi, tidak memblokir)" run 48975481668 (job 150635840322)
- rustc 1.100.1, profil release, satuan milidetik

| Skenario                               |    median |       p95 |       min |     CV |
|----------------------------------------|-----------|-----------|-----------|--------|
| render awal 100 baris                  |     0.073 |     0.088 |     0.068 |  17.6% |
| render awal 1000 baris                 |     0.909 |     0.924 |     0.890 |   1.0% |
| render awal 10000 baris                |     8.207 |     8.277 |     6.546 |   4.5% |
| ubah 1 dari 10.000 (tanpa memo)        |    14.484 |    15.219 |    13.278 |   3.6% |
| ubah 1 dari 10.000 (dengan memo)       |     2.533 |     2.586 |     2.238 |   3.1% |
| append 1 ke 10.000                     |    14.186 |    15.002 |    12.826 |   3.4% |
| prepend 1 ke 10.000                    |    14.673 |    15.208 |    14.059 |   2.9% |
| hapus 1 dari tengah 10.000             |    14.510 |    15.169 |    13.368 |   3.0% |
| tukar 2 baris dari 10.000              |    16.873 |    17.276 |    16.266 |   1.6% |
| balik urutan 1.000                     |     1.082 |     1.134 |     1.068 |   2.5% |
| ubah 1 dari 10.000 (komponen/baris)    |     0.001 |     0.001 |     0.001 |   7.9% |
| sinyal -> 1 subscriber (1.000 komp.)   |     0.001 |     0.001 |     0.000 |   5.9% |
| sinyal -> 100 subscriber (1.000 komp.) |     0.041 |     0.046 |     0.040 |   6.4% |
| sinyal -> 1000 subscriber (1.000 komp.) |     0.416 |     0.433 |     0.408 |   1.9% |

## Baseline lokal — sandbox Linux x86_64 (ZCode agent)

- Commit: `d31aa4a` (main, 2026-12-12)
- rustc 1.100.1, profil release, satuan milidetik

| Skenario                               |    median |       p95 |       min |     CV |
|----------------------------------------|-----------|-----------|-----------|--------|
| render awal 100 baris                  |     0.086 |     0.097 |     0.083 |   5.4% |
| render awal 1000 baris                 |     1.064 |     1.212 |     1.044 |   8.3% |
| render awal 10000 baris                |     9.954 |    10.722 |     9.799 |   2.6% |
| ubah 1 dari 10.000 (tanpa memo)        |    21.030 |    22.987 |    20.013 |   3.5% |
| ubah 1 dari 10.000 (dengan memo)       |     4.408 |     4.682 |     4.202 |   3.2% |
| append 1 ke 10.000                     |    19.799 |    21.516 |    18.837 |   3.9% |
| prepend 1 ke 10.000                    |    20.953 |    22.997 |    20.110 |   9.9% |
| hapus 1 dari tengah 10.000             |    20.552 |    22.540 |    19.693 |   9.8% |
| tukar 2 baris dari 10.000              |    24.532 |    29.552 |    24.009 |   9.7% |
| balik urutan 1.000                     |     1.411 |     1.455 |     1.388 |   8.9% |
| ubah 1 dari 10.000 (komponen/baris)    |     0.001 |     0.001 |     0.001 |   7.7% |
| sinyal -> 1 subscriber (1.000 komp.)   |     0.001 |     0.001 |     0.001 |   4.5% |
| sinyal -> 100 subscriber (1.000 komp.) |     0.047 |     0.055 |     0.046 |   5.6% |
| sinyal -> 1000 subscriber (1.000 komp.) |     0.492 |     0.507 |     0.478 |   1.8% |

## Catatan noise (TD-23)

Audit lama menyebut benchmark "bising ±25%". Pengukuran ulang di `d31aa4a`
menunjukkan CV 1,0–17,6% (median < 10%) pada kedua lingkungan — angka budget
25% tetap dipertahankan sebagai margin aman lintas runner CI (hardware runner
bisa berubah antar build GitHub), bukan karena noise terukur. Skenario di bawah
resolusi timer (`0.001`) dianggap "di bawah pengukuran" — bandingkan melalui
patch count deterministik (`patchcount`), bukan waktu.
