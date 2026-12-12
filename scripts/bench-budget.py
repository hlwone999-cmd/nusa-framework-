#!/usr/bin/env python3
"""Pembanding regression budget benchmark Nusa (TD-23, W6).

Membandingkan dua tabel hasil `cargo run --release -p transcendence-core
--example bench` (format markdown, lihat docs/benchmark.md):

    python3 scripts/bench-budget.py docs/benchmark-baseline.md baru.md
    python3 scripts/bench-budget.py --advisory baseline.md baru.md

Aturan (docs/benchmark-baseline.md):
- Regresi = median baru > baseline × 1,25 (+25%) untuk skenario yang bisa
  diukur (median >= 0.01 ms). Skenario "0.001" (di bawah resolusi timer)
  diabaikan — gunakan `patchcount` yang deterministik.
- CV baru > 30% = pengukuran bising; hasil dicap "ULANGI" (tidak melewati
  budget, tapi bukan bukti regresi).
- exit 0 = lulus; exit 1 = ada regresi (atau tabel tak bisa dibaca) kecuali
  `--advisory`, yang selalu exit 0 dan hanya melaporkan.
"""

from __future__ import annotations

import argparse
import re
import sys

BUDGET = 1.25
CV_BISYAR = 30.0
MIN_MEDIAN = 0.01  # ms; di bawah ini dianggap di bawah resolusi timer

BARIS = re.compile(
    r"^\s*\|\s*(.+?)\s*\|\s*([\d.]+)\s*\|\s*([\d.]+)\s*\|\s*([\d.]+)\s*\|\s*([\d.]+)%\s*\|\s*$"
)


def parse_tabel(path: str) -> dict[str, tuple[float, float]]:
    """Kembalikan {skenario: (median, cv)} dari tabel markdown bench."""
    hasil: dict[str, tuple[float, float]] = {}
    with open(path, encoding="utf-8") as f:
        for line in f:
            m = BARIS.match(line)
            if not m:
                continue
            nama, median, cv = m.group(1), float(m.group(2)), float(m.group(5))
            if nama.lower() == "skenario":
                continue
            hasil[nama] = (median, cv)
    return hasil


def bandingkan(baseline: dict[str, tuple[float, float]], baru: dict[str, tuple[float, float]]) -> tuple[bool, list[str]]:
    """Kembalikan (lulus, baris_laporan)."""
    lulus = True
    laporan: list[str] = []
    for nama, (base_med, _) in baseline.items():
        if nama not in baru:
            laporan.append(f"  LOMPAS   {nama}: tidak ada di hasil baru")
            lulus = False
            continue
        med, cv = baru[nama]
        if med < MIN_MEDIAN or base_med < MIN_MEDIAN:
            laporan.append(f"  DIABWAH  {nama}: median {base_med:.3f} → {med:.3f} (di bawah resolusi timer; pakai patchcount)")
            continue
        rasio = med / base_med
        if cv > CV_BISYAR:
            laporan.append(f"  ULANGI   {nama}: {base_med:.3f} → {med:.3f} ms (×{rasio:.2f}) — CV {cv:.1f}% > {CV_BISYAR:.0f}%, ukur ulang")
            continue
        if rasio > BUDGET:
            lulus = False
            laporan.append(f"  REGRESI  {nama}: {base_med:.3f} → {med:.3f} ms (×{rasio:.2f} > ×{BUDGET:.2f})")
        else:
            laporan.append(f"  OK       {nama}: {base_med:.3f} → {med:.3f} ms (×{rasio:.2f})")
    for nama in baru:
        if nama not in baseline:
            laporan.append(f"  BARU     {nama}: skenario baru (baseline belum punya)")
    return lulus, laporan


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("baseline", help="file tabel baseline (markdown)")
    ap.add_argument("baru", help="file tabel hasil baru (markdown)")
    ap.add_argument("--advisory", action="store_true", help="jangan gagalkan exit code, hanya lapor")
    args = ap.parse_args()

    base = parse_tabel(args.baseline)
    baru = parse_tabel(args.baru)
    if not base or not baru:
        print("ERROR: tabel tidak terbaca dari salah satu file", file=sys.stderr)
        return 1
    lulus, laporan = bandingkan(base, baru)
    print(f"Regression budget ×{BUDGET:.2f} — baseline: {args.baseline} | baru: {args.baru}")
    for baris in laporan:
        print(baris)
    if lulus:
        print("LULUS: tidak ada skenario melewati budget.")
        return 0
    if args.advisory:
        print("ADVISORY: budget terlampaui, tetapi mode advisory (exit 0).")
        return 0
    print("GAGAL: regresi terdeteksi — perbaiki atau perbarui baseline lewat PR dengan penjelasan.")
    return 1


if __name__ == "__main__":
    raise SystemExit(main())
