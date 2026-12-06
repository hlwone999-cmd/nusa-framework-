# ADR-011: Reaktivitas granular hibrida, owner scope, dan lifecycle komponen

Status: **Accepted** (diimplementasikan di Fase 1, 2026-12-04). Menindaklanjuti opsi 3
ADR-001 dan usulan ADR-002.

## Konteks

Sebelum Fase 1, setiap perubahan sinyal menandai runtime "kotor" dan fungsi render akar
dijalankan ulang seluruhnya; `memo` adalah satu-satunya cara melewati subtree. Komponen
tidak punya state atau lifecycle sendiri. Route, antrean perintah JS, task, dan interval
bersifat global per thread (known issues C2–C8).

Ketentuan Fase 1: jangan rewrite total, pertahankan `view!`, VDOM, `memo`, dan protokol
patch.

## Keputusan

### 1. Grafik reaktif push-dirty / pull-recompute (`reactive.rs`)

* **Source** (dimiliki tiap `Signal` dan `Computed`) menyimpan nomor versi dan daftar
  subscriber (`Weak<Observer>`).
* **Observer** punya tiga jenis: `Effect`, `Computed`, dan `Render` (render komponen).
  Status `Clean` / `Check` / `Dirty`.
* Menulis sinyal menaikkan versi, menandai subscriber langsung `Dirty` dan turunannya
  `Check` (push). Nilai dihitung ulang hanya saat dibaca atau saat effect di-flush
  (pull). Observer `Check` membandingkan versi sumbernya; bila tidak ada yang berubah,
  observer kembali `Clean` tanpa dijalankan.
* `computed` memakai `PartialEq`: bila hasil sama, versinya tidak naik (*equality
  cutoff*). Diamond dependency tidak menghasilkan glitch.
* Dependensi dilacak ulang setiap run (dependensi dinamis). Sumber yang tetap dibaca
  tidak didaftarkan ulang, sumber yang tidak dibaca lagi dilepas.
* `batch(f)` menunda effect sampai batch terluar selesai. Handler event, callback
  interval, dan poll task otomatis berjalan di dalam batch.
* `untrack(f)`, `Signal::with_untracked` / `get_untracked` membaca tanpa berlangganan.
* Effect yang memicu dirinya sendiri dihentikan setelah 10.000 putaran flush dengan
  diagnostik, bukan loop tak berujung.

### 2. Owner scope

* Setiap runtime, komponen, render komponen, dan effect punya **Owner**. Owner menyimpan
  anak, observer, task, interval, dan cleanup.
* `dispose` berjalan dengan urutan tetap: owner anak → observer → task di-*abort* →
  interval di-*cancel* → cleanup dalam urutan terbalik (LIFO).
* `spawn` dan `interval` mendaftar ke owner yang aktif. Task di-poll di dalam owner-nya,
  sehingga task yang dibuat handler milik komponen ikut batal saat komponen di-unmount
  (cancellation propagation). Interval yang owner-nya sudah di-dispose menjadi no-op.
* Di luar owner mana pun (mis. sebelum `Runtime::new`), effect dan task tetap hidup
  sampai dibatalkan manual; perilaku 0.1 dipertahankan.
* **Computed** (perbaikan review R1): computed didaftarkan ke owner tempat ia dibuat
  sebagai referensi lemah, jadi umurnya tetap ditentukan handle-nya. Saat owner
  di-dispose, computed dihentikan: langganan ke sumber dan daftar pengamatnya
  dikosongkan, fungsinya dilepas dan tidak dijalankan lagi.
  * `Computed::get` / `with` setelah dispose mengembalikan **nilai terakhir yang sudah
    dihitung** (beku), tidak menghitung ulang, dan tidak membuat langganan pada
    observer yang membacanya.
  * Bila belum pernah dihitung sebelum dispose, bacaan pertama menjalankan fungsinya
    sekali tanpa pelacakan, lalu nilainya beku.
  * `Computed::is_disposed()` memberi tahu keadaan ini.
  * Dipilih dibanding panic (handle yang disimpan di luar owner akan menjadi jebakan)
    dan dibanding terus menghitung tanpa langganan (hasilnya bisa basi tanpa
    disadari, dan fungsi bisa mengakses sumber daya yang sudah dibersihkan).

### 3. Komponen stateful

* `component(props, setup) -> ComponentNode` membuat node VDOM baru `Node::Component`.
  `setup` dijalankan **sekali** per instance dan mengembalikan fungsi render.
* Identitas instance = `TypeId` closure setup + key. Instance dipakai ulang di posisi
  yang sama (atau di key yang sama dalam daftar ber-key); bila identitas berbeda, instance
  lama di-unmount dan yang baru dibuat.
* Props diterima sebagai `Signal<P>` (`P: PartialEq + Clone`); induk yang merender ulang
  dengan props yang sama tidak memicu render anak.
* Render komponen adalah observer `Render`: hanya instance yang sinyalnya berubah yang
  dirender ulang, diurutkan dari yang paling dangkal, maksimum 100 putaran per update.
* VDOM tetap dipakai *di dalam* komponen: hasil render di-diff seperti sebelumnya dan
  menghasilkan patch yang sama.

### 4. Lifecycle

* `on_mount(f)`: setelah patch komponen diterapkan ke DOM/webview
  (`Runtime::after_apply`, dipanggil renderer web dan native).
* `on_cleanup(f)`: saat owner aktif di-dispose (komponen di-unmount, effect dijalankan
  ulang, atau runtime di-dispose).
* `on_unmount(f)`: seperti `on_cleanup` tetapi selalu terikat ke owner komponen terdekat,
  meskipun dipanggil dari dalam effect.
* `Runtime::dispose()` (juga dipanggil `Drop`) membersihkan seluruh pohon owner. Web
  `AppHandle::dispose` dan penutupan jendela desktop memanggilnya.

### 5. Konteks per runtime (isolasi)

* Setiap runtime punya `RuntimeCtx`: sinyal route, outbox perintah (`Navigate`, `Eval`),
  antrean komponen kotor, dan antrean `on_mount`.
* `router::current()` membaca route runtime yang aktif. `navigate()` di dalam runtime
  hanya memengaruhi runtime itu. Di luar runtime, `navigate()` disiarkan ke semua runtime
  hidup (kompatibel dengan 0.1).
* `js::eval` dan `navigate` masuk ke outbox runtime pemiliknya, bukan antrean global.
* Model *scope + epoch* P0 (ADR-001) digantikan grafik ini. Sinyal "detached" tidak lagi
  memicu semua runtime: hanya observer yang membacanya yang kotor.

### 6. Event "ready" di desktop

Halaman webview mengirim event sistem `0␟ready` setelah interpreter siap; hook
`on_mount` pertama di desktop menunggu event itu. Format event tidak berubah.

## Alternatif yang ditolak

* **Opsi 1 ADR-001 (sinyal langsung ke DOM, tanpa VDOM):** perlu menulis ulang `view!`,
  `memo`, SSR, dan protokol patch. Bertentangan dengan ketentuan "jangan rewrite".
* **Opsi 2 (utilitas di atas render akar):** tidak menyelesaikan C2; setiap perubahan
  tetap merender seluruh aplikasi.
* **Push-only (effect langsung dijalankan saat sinyal ditulis):** menghasilkan glitch
  pada diamond dependency dan kerja berulang; ditolak demi push-dirty/pull-recompute.

## Konsekuensi

* Render ulang hanya terjadi bila sinyal yang **dibaca** render berubah. Kode yang
  mengandalkan "setiap perubahan sinyal merender ulang semuanya" harus membaca sinyal itu
  di render atau memanggil `mark_dirty()` (lihat migrasi).
* Biaya per baca sinyal: satu pemeriksaan `run_id` (dedupe) dan push ke vektor.
  Berhenti berlangganan berbiaya O(jumlah subscriber sumber); lihat known issue C9.
* Aplikasi tanpa `component` tetap berjalan: fungsi render akar adalah satu komponen.

## Pengujian

`crates/nusa-core/src/tests_phase1.rs`: dependensi render, dependensi dinamis, computed
lazy + cutoff, diamond, cleanup effect, batch, untrack, effect yang memicu diri sendiri,
render per komponen, props, urutan lifecycle, pembatalan task/interval/effect saat
unmount, task milik komponen, komponen ber-key yang diurutkan ulang, uji acak 400 langkah,
dispose/drop runtime, `mark_dirty`, SSR komponen, isolasi route/perintah JS/timer
antar-runtime. E2E web: `tests/e2e/web.mjs` (komponen ber-key dengan `on_mount`).
