#!/usr/bin/env bash
# Memverifikasi artefak rilis yang dihasilkan `release.yml` (atau secara lokal).
# Tidak mempublikasikan apa pun.
#
#   scripts/verify-release-artifacts.sh <folder-artefak> [label-cli ...]
#
# Struktur yang diharapkan (sama dengan `actions/download-artifact@v4` tanpa
# `name`):
#   <folder>/crates/*.crate + SHA256SUMS
#   <folder>/cli-<label>/transcendence-cli-<versi>-<label>.tar.gz + .sha256
#
# Label default: x86_64-unknown-linux-gnu x86_64-pc-windows-msvc aarch64-apple-darwin.
# Memeriksa: checksum, tepat enam .crate publik berversi workspace dengan berkas
# lisensi, dan tiap arsip CLI berisi executable + LICENSE-MIT + LICENSE-APACHE +
# README.md (tidak ada berkas lain).
set -euo pipefail

DIR="${1:?folder artefak wajib}"
shift
LABELS=("$@")
[ ${#LABELS[@]} -gt 0 ] || LABELS=(x86_64-unknown-linux-gnu x86_64-pc-windows-msvc aarch64-apple-darwin)
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
DIR="$(cd "$DIR" && pwd)"

sha_check() { # <file-checksum> (dijalankan di foldernya)
  if command -v sha256sum >/dev/null; then sha256sum -c "$1"; else shasum -a 256 -c "$1"; fi
}
fail() { echo "error: $*" >&2; exit 1; }

VERSION=$(cd "$ROOT" && cargo metadata --no-deps --format-version 1 --locked |
  python3 -c 'import json,sys; print(next(p["version"] for p in json.load(sys.stdin)["packages"] if p["name"]=="transcendence"))')
CRATES=(transcendence transcendence-cli transcendence-core transcendence-macros transcendence-native transcendence-web)

echo "== crates (versi $VERSION)"
cd "$DIR/crates"
[ -f SHA256SUMS ] || fail "crates/SHA256SUMS tidak ada"
sha_check SHA256SUMS
# SHA256SUMS harus mencakup tepat enam .crate yang ada (tidak lebih, tidak kurang).
EXPECTED=$(for c in "${CRATES[@]}"; do echo "$c-$VERSION.crate"; done | sort)
GOT=$(ls *.crate | sort)
LISTED=$(awk '{print $2}' SHA256SUMS | sed 's/^\*//' | sort)
[ "$GOT" = "$EXPECTED" ] || fail "isi crates/ tidak sesuai:\n$GOT\n-- diharapkan --\n$EXPECTED"
[ "$LISTED" = "$EXPECTED" ] || fail "SHA256SUMS tidak mencakup tepat enam crate:\n$LISTED"
for c in "${CRATES[@]}"; do
  f="$c-$VERSION.crate"
  list=$(tar -tzf "$f")
  for need in Cargo.toml Cargo.toml.orig LICENSE-MIT LICENSE-APACHE README.md; do
    grep -qx "$c-$VERSION/$need" <<<"$list" || fail "$f tidak memuat $need"
  done
  # Manifest hasil normalisasi Cargo harus menyebut nama dan lisensi yang benar.
  manifest=$(tar -xzOf "$f" "$c-$VERSION/Cargo.toml")
  grep -qx "name = \"$c\"" <<<"$manifest" || fail "$f: nama package salah"
  grep -qx 'license = "MIT OR Apache-2.0"' <<<"$manifest" || fail "$f: lisensi salah"
  echo "ok $f"
done

for label in "${LABELS[@]}"; do
  echo "== cli-$label"
  d="$DIR/cli-$label"
  name="transcendence-cli-$VERSION-$label"
  [ -d "$d" ] || fail "artefak cli-$label tidak ada"
  cd "$d"
  [ "$(ls)" = "$(printf '%s\n' "$name.tar.gz" "$name.tar.gz.sha256")" ] ||
    fail "isi cli-$label tidak sesuai: $(ls | tr '\n' ' ')"
  sha_check "$name.tar.gz.sha256"
  exe=transcendence
  case "$label" in *windows*) exe=transcendence.exe ;; esac
  want=$(printf '%s\n' "$name/" "$name/LICENSE-APACHE" "$name/LICENSE-MIT" "$name/README.md" "$name/$exe" | sort)
  got=$(tar -tzf "$name.tar.gz" | sort)
  [ "$got" = "$want" ] || fail "isi $name.tar.gz tidak sesuai:\n$got"
  # Lisensi di arsip harus sama persis dengan milik repo.
  for l in LICENSE-MIT LICENSE-APACHE; do
    tar -xzOf "$name.tar.gz" "$name/$l" | cmp -s - "$ROOT/$l" || fail "$name/$l berbeda dari repo"
  done
  echo "ok $name.tar.gz"
done
echo "== semua artefak terverifikasi"
