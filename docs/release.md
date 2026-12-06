# Artefak rilis (Fase 5A)

Workflow [`release.yml`](../.github/workflows/release.yml) menghasilkan artefak
rilis **tanpa** mempublikasikan apa pun:

* tidak menjalankan `cargo publish` (hanya `--dry-run` lewat
  `scripts/check-distribution.sh`);
* tidak membuat GitHub Release dan tidak mengunggah ke mana pun selain artefak
  workflow (`actions/upload-artifact`, kedaluwarsa sesuai pengaturan repo);
* izin token hanya `contents: read`.

Publish ke crates.io dan pembuatan GitHub Release butuh persetujuan pemilik
proyek dan dikerjakan terpisah.

## Pemicu

| Pemicu | Kegunaan |
|---|---|
| `workflow_dispatch` | uji manual dari tab Actions |
| push tag `v*` | kandidat rilis; tag **harus** sama dengan `v<versi workspace>` (mis. `v0.1.0`), kalau tidak job gagal |
| pull request yang mengubah `release.yml` atau `scripts/package-cli.sh` | menguji workflow ini sendiri |

## Job

1. **Verifikasi + paket .crate** (Ubuntu):
   `scripts/check-distribution.sh` (lisensi, `cargo publish --workspace --dry-run`,
   proyek `transcendence new` dibangun dari isi package), lalu enam berkas
   `target/package/*.crate` + `SHA256SUMS` → artefak `crates`.
2. **CLI** (setelah job 1 lulus): `scripts/package-cli.sh` per platform →
   artefak `cli-<label>` berisi `transcendence-cli-<versi>-<label>.tar.gz`
   (executable, `LICENSE-MIT`, `LICENSE-APACHE`, `README.md`) dan `.sha256`.
   Skrip memeriksa `transcendence --version` = versi package.

| Label | Runner | Status platform (ADR-019) |
|---|---|---|
| `x86_64-unknown-linux-gnu` | ubuntu-24.04 | rilis awal |
| `x86_64-pc-windows-msvc` | windows-latest | beta (CLI dibangun; runtime framework belum divalidasi) |
| `aarch64-apple-darwin` | macos-latest | beta (idem) |

Executable CLI tidak bergantung pada WebKitGTK/WebView2; yang dibangun hanya
`transcendence-cli`.

## Lokal

```sh
scripts/package-cli.sh x86_64-unknown-linux-gnu dist-release
```

## Belum ada

* Penandatanganan artefak (signing/notarization macOS, Authenticode Windows),
  SBOM, dan provenance/attestation.
* Langkah publish crates.io dan pembuatan GitHub Release (butuh persetujuan).
