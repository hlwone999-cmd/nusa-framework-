#!/usr/bin/env bash
# Validasi distribusi (Fase 5A). Tidak mempublikasikan apa pun.
#
# 1. Graf dependensi tidak memuat crate `nusa` dari crates.io (milik proyek lain).
# 2. `cargo publish --workspace --dry-run`: semua crate framework bisa dipaket
#    dan dikompilasi dari isi package-nya saja.
# 3. CLI dibangun dari package-nya (seperti `cargo install transcendence-cli`),
#    lalu `nusa new` dijalankan di luar repo. Cargo.toml hasilnya harus memakai
#    `transcendence = "<versi>"` tanpa path dan tanpa `nusa`.
# 4. Proyek itu diuji (`cargo test`) terhadap crate hasil `cargo package` lewat
#    [patch.crates-io] di folder induknya, jadi Cargo.toml proyek tidak diubah.
#    Bila wasm-bindgen CLI tersedia, `nusa build web` juga dijalankan.
#
# Pemakaian: scripts/check-distribution.sh [folder-kerja] [--allow-dirty]
set -euo pipefail

ROOT=$(cd "$(dirname "$0")/.." && pwd)
WORK=""
DIRTY=()
for a in "$@"; do
  case "$a" in
    --allow-dirty) DIRTY=(--allow-dirty) ;;
    *) WORK="$a" ;;
  esac
done
WORK=${WORK:-$(mktemp -d)}
mkdir -p "$WORK"
WORK=$(cd "$WORK" && pwd)
cd "$ROOT"

CRATES=(transcendence-core transcendence-macros transcendence-web transcendence-native transcendence transcendence-cli)
VERSION=$(cargo metadata --format-version 1 --no-deps --locked |
  python3 -c 'import json,sys; print(next(p["version"] for p in json.load(sys.stdin)["packages"] if p["name"]=="transcendence"))')
echo "== versi framework: $VERSION, folder kerja: $WORK"

echo "== 1. tidak ada crate 'nusa' dari registry"
cargo metadata --format-version 1 --locked | python3 -c '
import json, sys
m = json.load(sys.stdin)
bad = [p["id"] for p in m["packages"] if p["name"] == "nusa" or p["name"].startswith("nusa-") and p["source"]]
sys.exit("crate nusa ditemukan: %s" % bad if bad else 0)'

echo "== 2. cargo publish --workspace --dry-run"
cargo publish --workspace --dry-run --locked "${DIRTY[@]}"

echo "== 3. CLI dari package, nusa new di luar repo"
PKG="$ROOT/target/package"
CARGO_TARGET_DIR="$WORK/cli-target" cargo build -q --locked \
  --manifest-path "$PKG/transcendence-cli-$VERSION/Cargo.toml"
NUSA="$WORK/cli-target/debug/nusa"
rm -rf "$WORK/proj" && mkdir -p "$WORK/proj/.cargo"
(cd "$WORK/proj" && "$NUSA" new demo-dist)
TOML="$WORK/proj/demo-dist/Cargo.toml"
grep -qx "transcendence = \"$VERSION\"" "$TOML" || { cat "$TOML"; echo "dependensi salah"; exit 1; }
if grep -Eq '(^|[^a-z-])nusa *=|path *=' "$TOML"; then cat "$TOML"; echo "ada nusa/path"; exit 1; fi

echo "== 4. build proyek terhadap crate hasil package"
for c in "${CRATES[@]}"; do
  [ "$c" = transcendence-cli ] && continue
  printf '[patch.crates-io.%s]\npath = "%s"\n' "$c" "$PKG/$c-$VERSION"
done >"$WORK/proj/.cargo/config.toml"
(cd "$WORK/proj/demo-dist" && cargo test -q)
if command -v wasm-bindgen >/dev/null; then
  (cd "$WORK/proj/demo-dist" && "$NUSA" build web && test -f dist/app_bg.wasm)
else
  echo "lewati nusa build web: wasm-bindgen CLI tidak ada"
fi
echo "== distribusi OK"
