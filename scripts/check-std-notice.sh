#!/usr/bin/env bash
# Pastikan toolchain aktif = toolchain rilis yang notice pustaka standarnya
# sudah diverifikasi (TD-37). THIRD-PARTY-LICENSES.md memuat
# share/doc/rust/COPYRIGHT-library.html dari toolchain yang membangun artefak,
# jadi toolchain atau berkas yang berbeda harus menggagalkan rilis.
#
#   scripts/check-std-notice.sh <versi-rustc> <sha256-COPYRIGHT-library.html>
set -euo pipefail

want_version="${1:?versi rustc}"
want_sha="${2:?SHA-256 COPYRIGHT-library.html}"
fail() { echo "error: $*" >&2; exit 1; }

version=$(rustc -V | tr -d '\r')
echo "toolchain: $version"
case "$version" in
  "rustc $want_version "*) ;;
  *) fail "toolchain aktif bukan $want_version (RELEASE_TOOLCHAIN): $version" ;;
esac

sysroot=$(rustc --print sysroot | tr -d '\r')
if command -v cygpath >/dev/null 2>&1; then sysroot=$(cygpath -u "$sysroot"); fi
file="$sysroot/share/doc/rust/COPYRIGHT-library.html"
[ -f "$file" ] || fail "$file tidak ada (komponen rustc)"
got=$(sha256sum "$file" | cut -d' ' -f1)
echo "COPYRIGHT-library.html: $got"
[ "$got" = "$want_sha" ] ||
  fail "notice pustaka standar berbeda dari yang diverifikasi ($want_sha); verifikasi ulang teksnya sebelum mengganti RELEASE_STD_NOTICE_SHA256"
echo "notice pustaka standar Rust $want_version terverifikasi"
