# ADR-012: `Patch::InsertBefore` dan protokol patch v2

Status: **Accepted** (diimplementasikan di Fase 1, 2026-12-04). Menutup known issue C1.

## Konteks

Protokol v1 hanya punya `Append` (tambah atau pindah ke akhir parent). Keyed diff yang
mengubah urutan harus memindah semua elemen setelah titik perubahan ke akhir. Diukur pada
daftar 10.000 baris (`examples/patchcount.rs`, deterministik):

| Skenario | Patch total v1 | Append v1 |
|---|---|---|
| prepend 1 | 10.007 | 10.003 |
| sisip 1 di tengah | 5.007 | 5.003 |
| tukar 2 baris | 9.990 | 9.990 |

Setiap `Append` adalah operasi DOM (`appendChild`) yang memicu layout ulang di browser.

## Evaluasi

| Opsi | Untung | Rugi |
|---|---|---|
| A. Tetap v1 | Tanpa perubahan protokol | Biaya DOM O(n) untuk prepend/sisip/tukar |
| B. `InsertBefore` + LIS | Jumlah perpindahan minimal; op DOM standar (`insertBefore`) | Variant `Patch` baru, versi protokol naik |
| C. `Move { from, to }` berbasis indeks | Ringkas | Renderer harus melacak indeks; rawan salah setelah `Remove` |

Dipilih **B**: operasi berbasis node (bukan indeks) cocok dengan model NodeId ADR-003 dan
dipetakan langsung ke `Node.insertBefore` di semua webview.

## Keputusan

* Variant baru `Patch::InsertBefore { parent, child, before }`: sisipkan atau pindahkan
  `child` tepat sebelum `before`, yang sudah menjadi anak `parent`.
* Format wire: `["ib", parent, child, before]`. Interpreter: `case "ib"` memanggil
  `parent.insertBefore(child, before)`.
* `wire::PROTOCOL_VERSION` dan `nusa.version` naik ke **2**. Renderer web sudah menolak
  interpreter dengan versi berbeda (ADR-010); desktop/mobile memakai interpreter yang
  di-embed di crate yang sama, sehingga selalu sinkron.
* Keyed diff:
  1. Awalan dengan key sama di-diff di tempat.
  2. Akhiran dengan key sama di-diff di tempat; elemen pertamanya menjadi *anchor*
     (id dibaca **setelah** diff karena diff bisa menghasilkan `Replace`).
  3. Bagian tengah: elemen lama dicari lewat key. Elemen yang termasuk *longest
     increasing subsequence* (LIS) dari indeks lamanya tidak dipindah. Sisanya, serta
     elemen baru, ditempatkan dari belakang ke depan dengan `InsertBefore` (atau `Append`
     bila tidak ada elemen sesudahnya).
  4. LIS dihitung dalam O(n log n).
* `Append` tetap dipakai untuk menambah di akhir dan untuk daftar tanpa key, sehingga
  aplikasi yang tidak memakai key menghasilkan patch yang sama seperti v1.

## Hasil (patch per pembaruan, 10.000 baris)

| Skenario | v1 | v2 |
|---|---|---|
| append 1 | 7 | 7 |
| prepend 1 | 10.007 | 7 |
| sisip 1 di tengah | 5.007 | 7 |
| hapus 1 dari tengah | 1 | 1 |
| tukar 2 baris | 9.990 | 2 |
| balik 1.000 | 1.000 | 999 |

Waktu `update_if_dirty` (render + diff) tidak berubah secara bermakna karena didominasi
render akar 10.000 baris; manfaatnya ada di sisi penerapan DOM, yang tidak diukur oleh
benchmark Rust (lihat docs/benchmark.md).

## Konsekuensi

* `Patch` berlabel **Internal** (ADR-010), tetapi kode yang mencocokkan `Patch` secara
  exhaustive harus menambah arm `InsertBefore` (dicatat di migrasi).
* Renderer pihak ketiga yang memakai interpreter sendiri harus mendukung op `"ib"` dan
  versi 2.

## Pengujian

`tests_phase1.rs`: `lis_mask`, jumlah perpindahan minimal (prepend, hapus/sisip tengah,
tukar, rotasi, balik), encoding wire, anchor yang di-`Replace`, uji acak 500 langkah yang
membandingkan DOM dan jumlah perpindahan dengan LIS O(n²) independen. E2E Chromium:
balik/prepend/hapus-tengah komponen ber-key, node DOM dan state bertahan.
