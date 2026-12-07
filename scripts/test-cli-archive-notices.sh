#!/usr/bin/env bash
# Uji arsip CLI + notice pihak ketiga (TD-37, Tahap 1-2). Tidak mempublikasikan
# apa pun. Butuh cargo-about 0.9.3 (PATH) dan Linux.
#
#   scripts/test-cli-archive-notices.sh [folder-kerja]
#
# Positif: arsip Linux punya THIRD-PARTY-LICENSES.md yang sama dengan hasil
# generate ulang. Negatif (harus gagal): notice hilang dari arsip, notice
# usang, label/artefak macOS (CLI maupun desktop) di distribusi publik.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
WORK="${1:-$(mktemp -d)}"
mkdir -p "$WORK"
WORK="$(cd "$WORK" && pwd)"
LABEL=x86_64-unknown-linux-gnu
pass() { echo "PASS: $*"; }

# expect_fail <deskripsi> <pola-pesan> <perintah...>
expect_fail() {
  local desc="$1" pattern="$2"
  shift 2
  if "$@" >"$WORK/log" 2>&1; then
    cat "$WORK/log"
    echo "FAIL: $desc: perintah lulus, seharusnya gagal" >&2
    exit 1
  fi
  if ! grep -q -- "$pattern" "$WORK/log"; then
    cat "$WORK/log"
    echo "FAIL: $desc: pesan tidak memuat '$pattern'" >&2
    exit 1
  fi
  pass "$desc"
}

repack() { # <folder-isi> <arsip-keluaran>
  (cd "$(dirname "$1")" && tar -czf "$2" "$(basename "$1")")
}

echo "== 1. arsip Linux dibuat dengan notice"
"$ROOT/scripts/package-cli.sh" "$LABEL" "$WORK/out" >/dev/null
ARCHIVE=$(ls "$WORK"/out/transcendence-cli-*-"$LABEL".tar.gz)
NAME=$(basename "$ARCHIVE" .tar.gz)
# (Ditampung ke variabel dulu: `tar | grep -q` gagal oleh SIGPIPE di bawah pipefail.)
LIST=$(tar -tzf "$ARCHIVE")
grep -qx "$NAME/THIRD-PARTY-LICENSES.md" <<<"$LIST"
NOTICE=$(tar -xzOf "$ARCHIVE" "$NAME/THIRD-PARTY-LICENSES.md")
grep -q '^| Target | `x86_64-unknown-linux-gnu` |$' <<<"$NOTICE"
pass "arsip memuat THIRD-PARTY-LICENSES.md untuk $LABEL"
"$ROOT/scripts/verify-cli-archive.sh" "$ARCHIVE" "$LABEL"
pass "verify-cli-archive menerima arsip yang benar"

rm -rf "$WORK/x" && mkdir -p "$WORK/x" && tar -xzf "$ARCHIVE" -C "$WORK/x"

echo "== 2. notice hilang"
cp -r "$WORK/x/$NAME" "$WORK/missing-$NAME"
rm "$WORK/missing-$NAME/THIRD-PARTY-LICENSES.md"
mkdir -p "$WORK/missing" && rm -rf "$WORK/missing/$NAME" && mv "$WORK/missing-$NAME" "$WORK/missing/$NAME"
repack "$WORK/missing/$NAME" "$WORK/missing/$NAME.tar.gz"
expect_fail "arsip tanpa THIRD-PARTY-LICENSES.md ditolak" "notice pihak ketiga wajib ada" \
  "$ROOT/scripts/verify-cli-archive.sh" "$WORK/missing/$NAME.tar.gz" "$LABEL"

echo "== 3. notice usang"
mkdir -p "$WORK/stale" && rm -rf "$WORK/stale/$NAME" && cp -r "$WORK/x/$NAME" "$WORK/stale/$NAME"
# Simulasi notice dari Cargo.lock lama: satu versi crate berbeda.
sed -i -E '0,/^\| `serde_json` \| [^|]+ \|/s//| `serde_json` | 0.0.1 |/' "$WORK/stale/$NAME/THIRD-PARTY-LICENSES.md"
! cmp -s "$WORK/stale/$NAME/THIRD-PARTY-LICENSES.md" "$WORK/x/$NAME/THIRD-PARTY-LICENSES.md"
repack "$WORK/stale/$NAME" "$WORK/stale/$NAME.tar.gz"
expect_fail "notice usang ditolak" "usang" \
  "$ROOT/scripts/verify-cli-archive.sh" "$WORK/stale/$NAME.tar.gz" "$LABEL"

echo "== 4. CLI macOS tidak masuk distribusi publik"
expect_fail "package-cli.sh menolak aarch64-apple-darwin" "TD-37 K1" \
  "$ROOT/scripts/package-cli.sh" aarch64-apple-darwin "$WORK/mac"
[ ! -e "$WORK/mac" ] || { echo "FAIL: folder keluaran macOS dibuat" >&2; exit 1; }
expect_fail "verify-cli-archive menolak label macOS" "TD-37 K1" \
  "$ROOT/scripts/verify-cli-archive.sh" "$ARCHIVE" aarch64-apple-darwin
mkdir -p "$WORK/art-cli/cli-aarch64-apple-darwin"
cp "$ARCHIVE" "$WORK/art-cli/cli-aarch64-apple-darwin/"
expect_fail "verify-release-artifacts menolak artefak cli-aarch64-apple-darwin" "TD-37 K1" \
  "$ROOT/scripts/verify-release-artifacts.sh" "$WORK/art-cli"
expect_fail "verify-release-artifacts menolak label macOS eksplisit" "TD-37 K1" \
  "$ROOT/scripts/verify-release-artifacts.sh" "$WORK/art-cli" aarch64-apple-darwin

echo "== 5. artefak desktop macOS tidak masuk distribusi publik"
mkdir -p "$WORK/art-desktop/desktop"
: >"$WORK/art-desktop/desktop/Showcase.dmg"
expect_fail "verify-release-artifacts menolak .dmg" "TD-37 K1" \
  "$ROOT/scripts/verify-release-artifacts.sh" "$WORK/art-desktop"
rm -rf "$WORK/art-desktop" && mkdir -p "$WORK/art-desktop/Showcase.app/Contents"
expect_fail "verify-release-artifacts menolak bundle .app" "TD-37 K1" \
  "$ROOT/scripts/verify-release-artifacts.sh" "$WORK/art-desktop"
expect_fail "transcendence licenses menolak target desktop macOS" "TD-37 K1" \
  bash -c "cd '$ROOT/examples/showcase' && cargo run -q --locked -p transcendence-cli -- licenses --no-install --target aarch64-apple-darwin"

echo "== semua uji arsip/notice lulus"
