#!/usr/bin/env bash
# Memverifikasi satu arsip CLI hasil `scripts/package-cli.sh`. Tidak
# mempublikasikan apa pun.
#
#   scripts/verify-cli-archive.sh <arsip.tar.gz> <label>
#
# Memeriksa:
# - label bukan target Apple (TD-37 K1: distribusi macOS diblokir);
# - isi arsip tepat: executable, LICENSE-MIT, LICENSE-APACHE, README.md,
#   THIRD-PARTY-LICENSES.md (tidak ada berkas lain);
# - LICENSE-MIT/LICENSE-APACHE sama persis dengan repo;
# - THIRD-PARTY-LICENSES.md sama persis dengan hasil `transcendence licenses`
#   untuk <label> dari repo ini (notice hilang atau usang = gagal). Butuh
#   cargo-about 0.9.3 dan toolchain Rust yang sama dengan saat pengemasan.
set -euo pipefail

ARCHIVE="${1:?arsip wajib}"
LABEL="${2:?label wajib}"
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
fail() { echo "error: $*" >&2; exit 1; }

case "$LABEL" in
  *apple* | *darwin* | *ios*) fail "arsip CLI $LABEL tidak boleh didistribusikan: TD-37 K1 (lisensi objc2 belum terverifikasi)" ;;
esac
[ -f "$ARCHIVE" ] || fail "arsip $ARCHIVE tidak ada"
ARCHIVE="$(cd "$(dirname "$ARCHIVE")" && pwd)/$(basename "$ARCHIVE")"
name=$(basename "$ARCHIVE" .tar.gz)
exe=transcendence
case "$LABEL" in *windows*) exe=transcendence.exe ;; esac

want=$(printf '%s\n' "$name/" "$name/LICENSE-APACHE" "$name/LICENSE-MIT" "$name/README.md" \
  "$name/THIRD-PARTY-LICENSES.md" "$name/$exe" | sort)
got=$(tar -tzf "$ARCHIVE" | sort)
[ "$got" = "$want" ] || fail "isi $name.tar.gz tidak sesuai (notice pihak ketiga wajib ada):\n$got"
for l in LICENSE-MIT LICENSE-APACHE; do
  tar -xzOf "$ARCHIVE" "$name/$l" | cmp -s - "$ROOT/$l" || fail "$name/$l berbeda dari repo"
done

TMP=$(mktemp -d)
trap 'rm -rf "$TMP"' EXIT
tar -xzOf "$ARCHIVE" "$name/THIRD-PARTY-LICENSES.md" >"$TMP/archived.md"
(cd "$ROOT" && cargo run -q --locked -p transcendence-cli -- licenses -p transcendence-cli \
  --target "$LABEL" --no-install --output "$TMP/fresh.md")
if ! cmp -s "$TMP/archived.md" "$TMP/fresh.md"; then
  diff -u "$TMP/fresh.md" "$TMP/archived.md" | head -40 >&2 || true
  fail "$name/THIRD-PARTY-LICENSES.md usang: berbeda dari hasil \`transcendence licenses --target $LABEL\` (dependensi atau toolchain berubah?)"
fi
echo "ok $name.tar.gz (termasuk THIRD-PARTY-LICENSES.md)"
