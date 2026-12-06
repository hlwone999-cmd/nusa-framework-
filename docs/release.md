# Artefak rilis (Fase 5A)

Workflow [`release.yml`](../.github/workflows/release.yml) menghasilkan artefak
rilis **tanpa** mempublikasikan apa pun:

* tidak menjalankan `cargo publish` (hanya `--dry-run` lewat
  `scripts/check-distribution.sh`);
* tidak membuat GitHub Release dan tidak mengunggah ke mana pun selain artefak
  workflow (`actions/upload-artifact`, kedaluwarsa sesuai pengaturan repo);
* izin token hanya `contents: read` (tidak bisa membuat Release atau tag);
* langkah pertama job verifikasi gagal bila workflow/skrip memuat `cargo publish`
  tanpa `--dry-run`, perintah/aksi pembuat GitHub Release, atau
  `CARGO_REGISTRY_TOKEN`.

Publish ke crates.io dan pembuatan GitHub Release butuh persetujuan pemilik
proyek dan dikerjakan terpisah.

## Pemicu

| Pemicu | Kegunaan |
|---|---|
| `workflow_dispatch` | uji manual dari tab Actions |
| push tag `v*` | kandidat rilis; tag **harus** sama dengan `v<versi workspace>` (mis. `v0.1.0`), kalau tidak job gagal |
| pull request yang mengubah `release.yml`, `scripts/package-cli.sh`, atau `scripts/verify-release-artifacts.sh` | menguji workflow ini sendiri |

## Job

1. **Verifikasi + paket .crate** (Ubuntu):
   `scripts/check-distribution.sh` (lisensi, `cargo publish --workspace --dry-run`,
   proyek `transcendence new` dibangun dari isi package), lalu enam berkas
   `target/package/*.crate` + `SHA256SUMS` (langsung diverifikasi dengan
   `sha256sum -c`) → artefak `crates`.
2. **CLI** (setelah job 1 lulus): `scripts/package-cli.sh` per platform →
   artefak `cli-<label>` berisi `transcendence-cli-<versi>-<label>.tar.gz`
   (executable, `LICENSE-MIT`, `LICENSE-APACHE`, `README.md`) dan `.sha256`.
   Skrip memeriksa `transcendence --version` = versi package dan memverifikasi
   `.sha256` yang baru dibuatnya.
3. **Verifikasi artefak + checksum** (setelah job 1 dan 2): mengunduh ulang
   semua artefak workflow dan menjalankan `scripts/verify-release-artifacts.sh`:
   * `SHA256SUMS` dan setiap `.sha256` cocok (`sha256sum -c`);
   * tepat enam `.crate` publik berversi workspace, dan `SHA256SUMS` mencakup
     tepat keenamnya;
   * setiap `.crate` memuat `Cargo.toml`, `Cargo.toml.orig`, `LICENSE-MIT`,
     `LICENSE-APACHE`, `README.md`, dengan nama dan lisensi yang benar;
   * ketiga arsip CLI ada, hanya berisi executable + `LICENSE-MIT` +
     `LICENSE-APACHE` + `README.md`, dan berkas lisensinya sama dengan milik repo;
   * executable Linux dari arsip dijalankan (`--version`).

Checkout di workflow ini mematikan `core.autocrlf`: runner Windows default-nya
mengubah LF menjadi CRLF, sehingga `LICENSE-*` di arsip Windows berbeda dari repo
(ditemukan oleh job 3 pada run 47650357618).

| Label | Runner | Status platform (ADR-019) |
|---|---|---|
| `x86_64-unknown-linux-gnu` | ubuntu-24.04 | rilis awal |
| `x86_64-pc-windows-msvc` | windows-latest | beta (CLI dibangun; runtime framework belum divalidasi) |
| `aarch64-apple-darwin` | macos-latest | beta (idem) |

Executable CLI tidak bergantung pada WebKitGTK/WebView2; yang dibangun hanya
`transcendence-cli`.

## Lokal

```sh
scripts/package-cli.sh x86_64-unknown-linux-gnu dist-release/cli-x86_64-unknown-linux-gnu
# setelah crates/ + SHA256SUMS disiapkan seperti job 1 di dist-release/crates:
scripts/verify-release-artifacts.sh dist-release x86_64-unknown-linux-gnu
```

Uji negatif lokal (2026-12-06): `.crate` dirusak satu byte, satu `.crate` dihapus
(walau `SHA256SUMS` dibuat ulang), arsip CLI dirusak, dan artefak platform yang
tidak ada — keempatnya membuat skrip verifikasi gagal (kode 1).

## Belum ada

* Penandatanganan artefak (signing/notarization macOS, Authenticode Windows),
  SBOM, dan provenance/attestation.
* Langkah publish crates.io dan pembuatan GitHub Release (butuh persetujuan).
