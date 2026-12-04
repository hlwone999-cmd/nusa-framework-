# ADR-002: Lifecycle dan ownership komponen

Status: **Proposed**

## Konteks
Komponen saat ini adalah fungsi atau `impl Component`, tanpa state sendiri dan tanpa
hook mount/unmount. State dibuat di fungsi setup aplikasi.

## Usulan
* Komponen memiliki *owner scope* (anak dari scope runtime, lihat ADR-001).
* `on_cleanup(f)` mendaftarkan pembersihan yang dipanggil tepat sekali ketika subtree
  komponen dihapus atau aplikasi di-dispose; task (`TaskHandle`) dan timer
  (`IntervalHandle`) yang dibuat di scope otomatis dibatalkan.
* Bergantung pada keputusan ADR-001 opsi 3.
