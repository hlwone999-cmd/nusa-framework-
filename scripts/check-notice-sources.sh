#!/usr/bin/env bash
# TD-37 K3: Source Code Form setiap komponen MPL-2.0 yang disebut di notice
# benar-benar dapat diunduh penerima, dan isinya sama dengan checksum di notice
# (= checksum Cargo.lock). Tidak mempublikasikan apa pun; butuh jaringan.
#
#   scripts/check-notice-sources.sh <THIRD-PARTY-LICENSES.md> [jumlah-minimal]
#
# Gagal bila: unduhan gagal, SHA-256 berbeda, atau jumlah entri MPL kurang dari
# [jumlah-minimal] (default 0).
set -euo pipefail

NOTICE="${1:?berkas notice wajib}"
MIN="${2:-0}"
fail() { echo "error: $*" >&2; exit 1; }
sum() { if command -v sha256sum >/dev/null; then sha256sum | cut -d' ' -f1; else shasum -a 256 | cut -d' ' -f1; fi; }

ENTRIES=$(sed -n '/^## Mozilla Public License 2.0: Source Code Form/,/^## /p' "$NOTICE" |
  sed -nE 's/^- `[^`]+`: <(https:\/\/static\.crates\.io\/crates\/[^>]+\.crate)> \(SHA-256 `([0-9a-f]{64})`\).*/\1 \2/p')
COUNT=$(grep -c . <<<"$ENTRIES" || true)
[ "$COUNT" -ge "$MIN" ] || fail "hanya $COUNT entri MPL-2.0 di $NOTICE (minimal $MIN)"
TMP=$(mktemp -d)
trap 'rm -rf "$TMP"' EXIT
while read -r url want; do
  [ -n "$url" ] || continue
  curl -sSfL --retry 3 -o "$TMP/pkg.crate" "$url" || fail "Source Code Form tidak dapat diunduh: $url"
  got=$(sum <"$TMP/pkg.crate")
  [ "$got" = "$want" ] || fail "$url: SHA-256 $got, notice menyebut $want"
  tar -tzf "$TMP/pkg.crate" >/dev/null || fail "$url bukan arsip .crate yang valid"
  echo "ok $url ($want)"
done <<<"$ENTRIES"
echo "== $COUNT Source Code Form MPL-2.0 dapat diakses dan cocok"
