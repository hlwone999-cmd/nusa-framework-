# ADR-003: NodeId dan urutan patch

Status: **Accepted**

## NodeId
* `u32`, dialokasikan oleh `Runtime`. `0` dicadangkan untuk root/event sistem.
* ID dari subtree yang dihapus/diganti **dipakai ulang**, tetapi baru setelah batch
  patch tempat penghapusan itu selesai dikirim. Ini mencegah renderer menerima
  `CreateElement` dengan ID yang masih menunjuk node lama di batch yang sama.
* Bila ID habis (tidak ada ID bebas dan penghitung mencapai `u32::MAX`), runtime panic
  dengan pesan eksplisit, bukan wrap-around diam-diam.

## Urutan patch dalam satu batch
1. Patch diemisi secara depth-first dalam urutan dokumen.
2. Node baru: `CreateElement`/`CreateText` → atribut (`SetAttr`) → `Listen` → anak-anaknya
   (rekursif) → `Append` ke induk. Node selalu lengkap sebelum dipasang.
3. Penggantian: subtree baru dibuat lengkap, lalu `Replace { old, new }`.
4. Penghapusan: `Remove { id }` untuk akar subtree; renderer melupakan seluruh ID di
   bawahnya.
5. Pemindahan (keyed): `Append` ulang node yang sudah ada memindahkannya ke akhir induk.
6. Perintah non-DOM (`Navigate`, `Eval`) selalu di akhir batch.

## Key
* Key harus unik di antara saudara. Key ganda menghasilkan diagnostik dan anak-anak
  tersebut di-diff berdasarkan posisi (tanpa key) agar tidak ada node yang hilang.

## Konsekuensi
Tanpa patch `InsertBefore`, prepend/sisip di tengah memindahkan banyak node
(lihat docs/benchmark.md). Penambahan `InsertBefore` adalah perubahan protokol wire
(ADR-010) dan dijadwalkan di P1.
