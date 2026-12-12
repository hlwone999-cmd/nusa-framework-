#!/usr/bin/env python3
"""Uji E2E desktop (Linux/X11) untuk kebijakan panic fail-fast (W4 — 5C,
D4/ADR-004): panic di callback interval TIDAK boleh menembus
`tao::EventLoop::run` (exit 101 tanpa dispose) seperti pada audit Fase 5 §11.

Skenario `panic` di fixture (NUSA_E2E_SCENARIO=panic) memasang interval yang
panik pada tick ke-3 (`panic-deliberate-probe`). Yang diharapkan setelah
perbaikan: diagnostik terstruktur di stderr (`[nusa] error: PANIC ...` +
`runtime gagal — fail-fast (D4/ADR-004)`), cleanup (dispose + shutdown), lalu
proses keluar dengan kode **1** — bukan 101.

Prasyarat: Xvfb, `cargo build -p nusa-e2e-lifecycle`.
Jalankan: python3 tests/e2e/panic-policy.py target/debug/nusa-e2e-lifecycle
"""
import os, select, shutil, subprocess, sys, tempfile, time

binary = sys.argv[1]
tmp = tempfile.mkdtemp(prefix="nusa-e2e-panic-")
LOG = os.path.join(tmp, "e2e.log")
ERR = os.path.join(tmp, "stderr.log")


def start_xvfb():
    """Mulai Xvfb pada display yang dipilih sendiri (`-displayfd`) supaya aman
    dijalankan berdampingan dengan skrip X11 lain."""
    r, w = os.pipe()
    xvfb = subprocess.Popen(["Xvfb", "-displayfd", str(w), "-screen", "0",
                             "800x600x24"],
                            pass_fds=(w,), stdout=subprocess.DEVNULL,
                            stderr=subprocess.DEVNULL)
    os.close(w)
    num = ""
    deadline = time.time() + 30
    while time.time() < deadline:
        if xvfb.poll() is not None:
            raise AssertionError("Xvfb keluar sebelum menyebut nomor display")
        if select.select([r], [], [], 1)[0]:
            num = os.read(r, 64).decode().strip()
            if num:
                break
    os.close(r)
    if not num.isdigit():
        raise AssertionError(f"Xvfb tidak menyebut nomor display: {num!r}")
    return xvfb, f":{num}"


xvfb, disp = start_xvfb()
app = None
try:
    env = dict(os.environ, DISPLAY=disp,
               NUSA_DATA_DIR=os.path.join(tmp, "data"), NUSA_E2E_LOG=LOG,
               NUSA_E2E_SCENARIO="panic")
    with open(ERR, "w") as ef:
        app = subprocess.Popen([binary], env=env, stdout=subprocess.DEVNULL,
                               stderr=ef)

    def read_log():
        return open(LOG).read() if os.path.exists(LOG) else ""

    # Interval harus terpasang dulu (bukti aplikasi hidup dan skenario aktif).
    # Runner CI bisa lambat memulai proses WebKit (±60 dtk — lihat
    # desktop-close.py), jadi batasnya longgar.
    deadline = time.time() + 90
    while time.time() < deadline:
        assert app.poll() is None, \
            f"aplikasi keluar sebelum probe armed (kode {app.returncode})"
        if "e2e:panic=armed" in read_log():
            break
        time.sleep(0.1)
    else:
        raise AssertionError("skenario panic tidak armed dalam 90 dtk")
    print("ok    panic: interval probe armed (tick ke-3 akan panik)")

    code = app.wait(timeout=30)
    err = open(ERR).read()
    print(f"proses keluar dengan kode {code}")
    assert code == 1, \
        f"fail-fast harus keluar kode 1 (D4/ADR-004), dapat {code} — 101 berarti panic menembus event loop tanpa cleanup"
    assert "panic-deliberate-probe" in err, \
        f"pesan panic harus berjejak di stderr:\n{err[-2000:]}"
    assert "[nusa] error: PANIC" in err, \
        f"diagnostik terstruktur PANIC tidak ada:\n{err[-2000:]}"
    assert "runtime gagal — fail-fast (D4/ADR-004)" in err, \
        f"penanda runtime gagal tidak ada:\n{err[-2000:]}"
    assert "fail-fast (D4/ADR-004): proses keluar kode 1 setelah cleanup" in err, \
        f"penanda cleanup sebelum keluar tidak ada:\n{err[-2000:]}"
    print("ok    panic: diagnostik terstruktur + cleanup + exit 1 (bukan 101)")
finally:
    if app is not None and app.poll() is None:
        app.kill()
    xvfb.kill()
    shutil.rmtree(tmp, ignore_errors=True)
