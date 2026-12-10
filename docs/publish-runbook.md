# Runbook publish hari-H ke crates.io (AUD-05 + AUD-14)

Prosedur operasional untuk hari publikasi prarilis 0.1.0. Mengikuti resep R5
laporan audit eksternal (2026-12-10) dan melengkapi
[distribution.md](distribution.md) (keputusan penamaan) serta
[release.md](release.md) (artefak rilis tanpa publish).

> **Konteks AUD-05:** keenam nama crate dicek via API crates.io pada
> 2026-12-10 dan semuanya masih tersedia (HTTP 404). crates.io **tidak
> mendukung reservasi nama tanpa publish**, sehingga mitigasi risiko
> name-squatting adalah: jadikan publikasi sesegera mungkin setelah pra-syarat
> terpenuhi, dan jalankan ulang pemeriksaan nama (Langkah 2) tepat sebelum
> publish. Bila sebuah nama ternyata sudah diambil, hentikan runbook dan
> putuskan penamaan alternatif bersama pemilik proyek (jangan publish setengah
> set).

> **Konteks AUD-14:** seluruh crate internal memakai lockstep `=0.1.0`
> (`transcendence-*` saling menunjuk versi persis). Konsekuensinya: setiap
> rilis adalah **enam publish berurutan dengan urutan tetap**, dan `yank`
> pada satu crate mengunci seluruh set versi tersebut. Versi `0.x` sah untuk
> prarilis (SemVer 0.x membolehkan perubahan breaking antar minor); label
> Stable/Experimental di [api-status.md](api-status.md) tetap menjadi
> ekspektasi resmi.

## Langkah 0 — Pra-syarat

1. Akun crates.io terverifikasi (email dikonfirmasi) dan `cargo login` dengan
   token pribadi pemilik proyek. Token **tidak pernah** ditaruh di repo atau
   skrip workflow — penjaga [release.md](release.md) menolak keberadaan
   `CARGO_REGISTRY_TOKEN` di workflow.
2. Semua perbaikan pra-publish sudah tuntas di komit rilis: AUD-01..04
   (CSP, dev server, CI hardening, metadata docs.rs), AUD-08 (sinkron versi
   docstring), AUD-12 (SECURITY.md).
3. **Teks publik jujur soal CSP (AUD-01):** description crate dan README
   **tidak boleh** mengklaim "mengeksekusi tanpa `unsafe-inline`". Gunakan
   frasa dari [csp.md](csp.md): *resource eksternal default-deny; eval kode
   tepercaya via `js::eval`; CSP ketat menyusul.*
4. **Kebijakan bahasa (AUD-13, [ADR-025](adr/025-language-policy.md)):**
   README akar dan description keenam crate berbahasa Inggris,
   `README.id.md` tersedia, dan catatan gaya pesan runtime Indonesia
   ditulis di README sebelum publish.
5. CI hijau di komit rilis (ci.yml, supply-chain.yml, release.yml).
6. Dry-run final: `cargo publish --workspace --dry-run` (bagian dari
   `scripts/check-distribution.sh`) lulus.

## Langkah 1 — Pemeriksaan ulang nama (AUD-05)

```sh
for n in transcendence transcendence-core transcendence-macros \
         transcendence-web transcendence-native transcendence-cli; do
  code=$(curl -s -o /dev/null -w '%{http_code}' https://crates.io/api/v1/crates/$n)
  echo "$n: $code" # wajib 404 semuanya
done
```

Bila ada yang bukan 404 → **berhenti**, jangan publish; eskalasi ke keputusan
penamaan (lihat catatan konteks AUD-05 di atas).

## Langkah 2 — Publish berurutan sesuai graf dependensi

```sh
cargo publish -p transcendence-core
cargo publish -p transcendence-macros   # deps: core
cargo publish -p transcendence-web      # deps: core
cargo publish -p transcendence-native   # deps: core (boleh paralel dengan web)
cargo publish -p transcendence          # deps: core, macros, (web|native)
cargo publish -p transcendence-cli      # deps: core
```

Catatan:

* `transcendence-web` dan `transcendence-native` boleh dipublish berurutan
  tanpa jeda; keduanya hanya bergantung pada `core`.
* Setiap `cargo publish` mengunggah dan **mengunci versi**; bila satu gagal
  di tengah (mis. validasi metadata), perbaiki dan ulangi dari crate yang
  gagal — crate yang sudah sukses tidak perlu diulang karena lockstep
  `=0.1.0` sudah terpenuhi di registry.

## Langkah 3 — Tag dan GitHub Release (manual)

```sh
git tag -a v0.1.0 -m "Transcendence Framework 0.1.0 (prarilis)"
git push origin v0.1.0
```

* Tag **harus** sama dengan `v<versi workspace>` (`v0.1.0`), kalau tidak job
  release gagal (lihat [release.md](release.md)).
* GitHub Release dibuat **manual** oleh pemilik (bukan otomatis), sesuai
  penjaga release.yml; lampirkan `SHA256SUMS` dari artefak workflow release.

## Langkah 4 — Verifikasi pasca-publish

1. Pantau build docs.rs pertama untuk keenam crate (khususnya
   `transcendence-native` dan `transcendence`): halaman dokumentasi harus
   terbangun pada target `wasm32-unknown-unknown` (metadata AUD-04), bukan
   "failed to build". Bila gagal, perbaiki metadata docs.rs dan rilis `0.1.1`.
2. Cek halaman crates.io `transcendence`: deskripsi, lisensi, link repository,
   dan README tampil benar.
3. Uji konsumen: `cargo add transcendence` di proyek baru +
   `cargo install transcendence-cli` lalu jalankan `transcendence new`.

## Keputusan menyusul (tidak memblokir 0.1.0)

* Signing artefak, SBOM, dan provenance — pekerjaan menuju 1.0 (audit §7.4).
* Renam repositori bernama bersih dan arahkan field `repository` di
  Cargo.toml (AUD-15, R8).
* Kebijakan yank: ingat bahwa yank satu crate mengunci seluruh set `0.1.0`
  (AUD-14); utamakan rilis perbaikan `0.1.x` daripada yank.
