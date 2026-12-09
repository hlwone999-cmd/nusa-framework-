#!/usr/bin/env bash
# Validasi distribusi (Fase 5A). Tidak mempublikasikan apa pun.
#
# 1. Graf dependensi tidak memuat crate `nusa` dari crates.io (milik proyek lain);
#    field `license` dan file LICENSE-MIT/LICENSE-APACHE ada di setiap crate publik.
# 2. `cargo publish --workspace --dry-run`: semua crate framework bisa dipaket
#    dan dikompilasi dari isi package-nya saja.
# 3. CLI dibangun dari package-nya (seperti `cargo install transcendence-cli`),
#    lalu `transcendence new` dijalankan di luar repo. Cargo.toml hasilnya harus memakai
#    `transcendence = "<versi>"` tanpa path dan tanpa `nusa`.
# 4. Proyek itu diuji (`cargo test`) terhadap crate hasil `cargo package` lewat
#    [patch.crates-io] di folder induknya, jadi Cargo.toml proyek tidak diubah.
#    Bila wasm-bindgen CLI tersedia, `transcendence build web` juga dijalankan.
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

echo "== 1b. lisensi: field dan file di setiap crate publik"
HOLDER="Copyright (c) 2026 Femas Syahrul Khusnaini"
for f in LICENSE-MIT LICENSE-APACHE; do
  head -3 "$f" | grep -qxF "$HOLDER" || { echo "$f tanpa notice '$HOLDER'"; exit 1; }
done
cargo metadata --format-version 1 --no-deps --locked | python3 -c '
import json, sys
bad = [p["name"] for p in json.load(sys.stdin)["packages"]
       if p.get("publish") != [] and p["license"] != "MIT OR Apache-2.0"]
sys.exit("license salah: %s" % bad if bad else 0)'
for c in "${CRATES[@]}"; do
  for f in LICENSE-MIT LICENSE-APACHE; do
    cmp -s "$f" "crates/$c/$f" || { echo "crates/$c/$f tidak sama dengan $f di akar"; exit 1; }
  done
  LIST=$(cargo package -p "$c" --list --locked "${DIRTY[@]}")
  for f in LICENSE-MIT LICENSE-APACHE README.md; do
    grep -qx "$f" <<<"$LIST" || { echo "$c: $f tidak terpaket"; exit 1; }
  done
done

echo "== 2. cargo publish --workspace --dry-run"
cargo publish --workspace --dry-run --locked "${DIRTY[@]}"

echo "== 3. CLI dari package, transcendence new di luar repo"
PKG="$ROOT/target/package"
# Sejak Phase 2, CLI bergantung pada `transcendence-core` (CSP dev server).
# Package CLI tidak lagi bisa dibangun sendirian dari crates.io selama core belum
# dipublikasikan; patch ke package core yang baru saja dibuat, seperti urutan
# publish sungguhan (core lebih dulu). Lock package diperbarui untuk patch ini,
# jadi `--locked` tidak dipakai; `--offline` memakai cache hangat dari langkah 2.
CARGO_TARGET_DIR="$WORK/cli-target" cargo build -q --offline \
  --config "patch.crates-io.transcendence-core.path='$PKG/transcendence-core-$VERSION'" \
  --manifest-path "$PKG/transcendence-cli-$VERSION/Cargo.toml"
CLI="$WORK/cli-target/debug/transcendence"
rm -rf "$WORK/proj" && mkdir -p "$WORK/proj/.cargo"
(cd "$WORK/proj" && "$CLI" new demo-dist)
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
  (cd "$WORK/proj/demo-dist" && "$CLI" build web && test -f dist/app_bg.wasm)
else
  echo "lewati transcendence build web: wasm-bindgen CLI tidak ada"
fi
echo "== distribusi OK"
