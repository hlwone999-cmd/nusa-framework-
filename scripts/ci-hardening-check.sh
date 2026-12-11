#!/usr/bin/env bash
# Penjaga hardening CI (Phase 3 / D15; TD-21, TD-22, TD-38, TD-39, TD-40).
# Gagal (exit 1) bila salah satu dilanggar:
#   1. ada `uses:` yang tidak di-pin ke SHA 40 karakter (TD-38, TD-22);
#   2. ada token GitHub tertanam di URL remote di workflow (TD-21/TD-40);
#   3. ada workflow tanpa blok `permissions` di tingkat atas (TD-39).
# Jalankan lokal: bash scripts/ci-hardening-check.sh
set -euo pipefail
cd "$(dirname "$0")/.."

err=0
# 1. Semua uses: harus di-pin SHA-40.
bad_uses=$(grep -hE '^\s*(-\s*)?uses:' .github/workflows/*.yml |
  grep -Ev '@[0-9a-fA-F]{40}( |$)' || true)
if [ -n "$bad_uses" ]; then
  echo "GAGAL: ada uses: yang tidak di-pin SHA-40:"
  echo "$bad_uses"
  err=1
fi
# 2. Token tidak boleh ada di URL remote (pola user:pass@host atau
#    x-access-token di dalam URL).
bad_token=$(grep -nE 'x-access-token:[^ ]*@github\.com|://[^/@: ]+:[^/@ ]+@github\.com' \
  .github/workflows/*.yml || true)
if [ -n "$bad_token" ]; then
  echo "GAGAL: token tertanam di URL remote:"
  echo "$bad_token"
  err=1
fi
# 3. Setiap workflow punya permissions di tingkat atas.
for f in .github/workflows/*.yml; do
  if ! grep -q '^permissions:' "$f"; then
    echo "GAGAL: workflow tanpa permissions: $f"
    err=1
  fi
done
if [ "$err" -ne 0 ]; then
  exit 1
fi
echo "ok    ci-hardening: uses: di-pin SHA-40, 0 token di URL, permissions lengkap"
