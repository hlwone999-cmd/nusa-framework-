# Distribusi dan rantai pasok (Fase 5A)

Status per 2026-12-06. Keputusan pemilik: D1 (distribusi crates.io dengan nama
baru), D2 (platform rilis awal). Lihat [ADR-018](adr/018-distribution-crate-naming.md)
dan [ADR-019](adr/019-phase5-owner-decisions.md).

**Belum ada yang dipublikasikan.** Publish sungguhan butuh persetujuan terpisah
dari pemilik proyek. Lisensi sudah diputuskan (lihat [Lisensi](#lisensi)).

## Nama package

| Package lama | Package baru | Isi | Dipublikasikan? |
|---|---|---|---|
| `nusa` | `transcendence` | facade: API publik, `launch`, re-export backend | ya (satu-satunya dependensi aplikasi) |
| `nusa-core` | `transcendence-core` | reaktif, VDOM, diff, router, executor, SSR, `testing` | ya, crate implementasi |
| `nusa-macros` | `transcendence-macros` | proc-macro `view!` | ya, crate implementasi |
| `nusa-web` | `transcendence-web` | renderer wasm32 | ya, crate implementasi |
| `nusa-native` | `transcendence-native` | renderer webview (tao + wry) | ya, crate implementasi |
| `nusa-cli` | `transcendence-cli` | CLI, binary `transcendence` (dulu `nusa`) | ya (dipasang dengan `cargo install`) |
| `counter`, `todo`, `showcase`, `nusa-e2e-lifecycle` | tidak berubah | contoh dan fixture E2E | tidak (`publish = false`) |

Crate implementasi harus dipublikasikan karena crates.io mewajibkan semua
dependensi `transcendence` juga ada di registry. README-nya mengarahkan pengguna
ke `transcendence`.

Ketersediaan nama di crates.io (API `https://crates.io/api/v1/crates/<nama>`,
diperiksa 2026-12-06 08:12 UTC): `transcendence`, `transcendence-core`,
`transcendence-macros`, `transcendence-web`, `transcendence-native`,
`transcendence-cli` → **404 (belum dipakai)**. `nusa` → dipakai proyek lain
(0.1.9, repository SoundRabbit/Kagura). Nama yang tersedia hari ini **tidak
dicadangkan**: periksa ulang tepat sebelum publish pertama.

### Legacy compatibility identifiers

Executable CLI bernama `transcendence` (D9, [ADR-021](adr/021-cli-executable-name.md));
`nusa` tidak dipasang lagi, juga tidak sebagai alias. Flag `--nusa-path` menjadi
`--transcendence-path`.

Identifier berikut **sengaja dipertahankan** sebagai *legacy compatibility
identifiers*, karena menggantinya mengubah runtime API, protokol IPC, atau lokasi
data:

* objek `window.nusa` dan interpreter `nusa.js`;
* variabel lingkungan `NUSA_*` (`NUSA_PATH`, `NUSA_DATA_DIR`, `NUSA_DEBUG`, `NUSA_E2E_*`);
* prefix error perangkat `[nusa:denied]`, `[nusa:unsupported]`, `[nusa:platform]`.

Identifier internal lain yang juga belum diganti (bukan API yang dijanjikan):
endpoint dev server `/__nusa/version`, tag `<nusa-blocked>`, prefix log `[nusa]`,
nama thread `nusa-timer`, pesan panic `Nusa:`.

## Graf dependensi

```text
transcendence ──┬── transcendence-core
                ├── transcendence-macros   (proc-macro; keluaran memakai ::transcendence::)
                ├── transcendence-web      [cfg(target_arch = "wasm32")] ── transcendence-core
                └── transcendence-native   [cfg(not(wasm32))]            ── transcendence-core
transcendence-cli   (tanpa dependensi internal; template menulis dependensi `transcendence`)
```

Dependensi internal memakai `path` + `version = "=0.1.0"` di
`[workspace.dependencies]`. Versinya dipatok persis karena crate dirilis
bersamaan: protokol wire, `nusa.js` (tertanam di core), dan path keluaran macro
harus cocok. Konsekuensinya, setiap rilis menaikkan versi semua crate sekaligus.

## Metadata

Diwarisi dari `[workspace.package]`: `version`, `edition = "2021"`, `license`,
`repository`. Per crate: `description`, `readme = "README.md"`, `keywords`,
`categories`. `rust-version` (MSRV) **belum** dideklarasikan karena belum ada
pengujian dengan toolchain lama; yang teruji hanya rustc 1.97.0.

## Lisensi

**Disetujui pemilik proyek** (2026-12-06, [ADR-020](adr/020-license.md)):

* SPDX: `MIT OR Apache-2.0` (field `license` di `[workspace.package]`, diwarisi
  keenam crate publik).
* Copyright holder: **Femas Syahrul Khusnaini**.
* Notice: `Copyright (c) 2026 Femas Syahrul Khusnaini` (tahun commit pertama
  `e4404e1`, 2026-12-04).
* `LICENSE-MIT`: teks MIT resmi (sama kata per kata dengan teks SPDX `MIT`,
  hanya pembungkusan baris berbeda) dengan notice di atas.
* `LICENSE-APACHE`: baris notice, satu baris kosong, lalu teks Apache License
  2.0 resmi dari `https://www.apache.org/licenses/LICENSE-2.0.txt` **tanpa
  perubahan byte** (SHA-256 teks resmi
  `cfc7749b96f63bd31c3c42b5c471bf756814053e847c10f3eb003417bc523d30`).
* Salinan kedua file ada di setiap folder crate agar ikut terpaket;
  `scripts/check-distribution.sh` memeriksa salinan itu identik dengan file di
  akar repo dan ada di `cargo package --list`.
* Lisensi dependensi pihak ketiga tidak diubah.

## Validasi

`scripts/check-distribution.sh` (dijalankan juga oleh job CI "Distribusi"):

1. graf dependensi tidak memuat crate `nusa` dari registry;
2. `cargo publish --workspace --dry-run --locked`;
3. CLI dibangun dari package-nya, lalu `transcendence new` dijalankan di luar repo;
   Cargo.toml hasilnya harus `transcendence = "<versi>"`, tanpa path dan tanpa `nusa`;
4. proyek itu menjalankan `cargo test` dan `transcendence build web` terhadap crate hasil
   `cargo package` lewat `[patch.crates-io]` di folder induknya.

Batasan: langkah 4 mensimulasikan registry dengan patch lokal. Instalasi dari
crates.io sungguhan baru bisa dibuktikan setelah publish.

## Urutan publish (nanti, setelah disetujui)

`transcendence-core` → `transcendence-macros` → `transcendence-web` →
`transcendence-native` → `transcendence` → `transcendence-cli`.
`cargo publish --workspace` mengurutkan ini otomatis.

Artefak rilis (tanpa publish): [release.md](release.md).

Checklist sebelum publish sungguhan:

- [x] lisensi diputuskan pemilik dan file lisensi ada (ADR-020);
- [ ] nama di crates.io diperiksa ulang;
- [ ] persetujuan publish dari pemilik;
- [ ] CI hijau di commit yang akan dipublikasikan, termasuk job Distribusi;
- [ ] versi workspace dan `=versi` di `[workspace.dependencies]` dinaikkan bersama;
- [ ] workflow "Supply chain" (`cargo deny` + `cargo audit`) hijau di commit itu ([supply-chain.md](supply-chain.md)).
