#!/usr/bin/env bash
# Membangun executable `transcendence` (release) dan mengemasnya menjadi arsip
# yang siap dilampirkan ke rilis. Tidak mempublikasikan apa pun.
#
#   scripts/package-cli.sh <label-platform> <folder-keluaran>
#
# Contoh: scripts/package-cli.sh x86_64-unknown-linux-gnu dist-release
# Hasil:  <folder>/transcendence-cli-<versi>-<label>.tar.gz dan .sha256
# Isi arsip: executable, LICENSE-MIT, LICENSE-APACHE, README.md,
# THIRD-PARTY-LICENSES.md (TD-37; dibuat `transcendence licenses` untuk target
# <label>, butuh cargo-about 0.9.3 terpasang).
#
# Label = target triple. Target Apple ditolak: distribusi macOS diblokir
# sampai TD-37 K1 (lisensi objc2) diselesaikan.
set -euo pipefail

LABEL="${1:?label platform wajib, mis. x86_64-unknown-linux-gnu}"
OUT="${2:?folder keluaran wajib}"
case "$LABEL" in
  *apple* | *darwin* | *ios*)
    echo "error: arsip CLI $LABEL tidak dibuat: distribusi macOS diblokir (TD-37 K1, lisensi objc2 belum terverifikasi)" >&2
    exit 1
    ;;
esac
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"

VERSION=$(cargo metadata --no-deps --format-version 1 --locked |
  python3 -c 'import json,sys; print(next(p["version"] for p in json.load(sys.stdin)["packages"] if p["name"]=="transcendence-cli"))')

cargo build -p transcendence-cli --release --locked

EXE=transcendence
case "$(uname -s)" in MINGW* | MSYS* | CYGWIN*) EXE=transcendence.exe ;; esac
BIN="$ROOT/target/release/$EXE"
test -x "$BIN" || { echo "error: $BIN tidak ada" >&2; exit 1; }

# Executable harus melaporkan versi yang sama dengan package-nya.
GOT=$("$BIN" --version)
test "$GOT" = "transcendence $VERSION" || {
  echo "error: '$BIN --version' = '$GOT', diharapkan 'transcendence $VERSION'" >&2
  exit 1
}

NAME="transcendence-cli-$VERSION-$LABEL"
mkdir -p "$OUT"
OUT="$(cd "$OUT" && pwd)"
STAGE="$OUT/$NAME"
rm -rf "$STAGE"
mkdir -p "$STAGE"
cp "$BIN" LICENSE-MIT LICENSE-APACHE "$STAGE/"
cp crates/transcendence-cli/README.md "$STAGE/README.md"
# Notice pihak ketiga untuk executable ini (gagal = tidak ada arsip).
"$BIN" licenses -p transcendence-cli --target "$LABEL" --no-install \
  --output "$STAGE/THIRD-PARTY-LICENSES.md"

(cd "$OUT" && tar -czf "$NAME.tar.gz" "$NAME")
rm -rf "$STAGE"

if command -v sha256sum >/dev/null; then
  (cd "$OUT" && sha256sum "$NAME.tar.gz" >"$NAME.tar.gz.sha256" && sha256sum -c "$NAME.tar.gz.sha256")
else
  (cd "$OUT" && shasum -a 256 "$NAME.tar.gz" >"$NAME.tar.gz.sha256" && shasum -a 256 -c "$NAME.tar.gz.sha256")
fi

echo "== $OUT/$NAME.tar.gz"
cat "$OUT/$NAME.tar.gz.sha256"
