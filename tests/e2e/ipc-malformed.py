#!/usr/bin/env python3
"""Uji E2E desktop (Linux/X11) untuk gerbang IPC (5D, U6): halaman yang
sungguhan mengirim payload IPC rusak/oversize lewat `window.ipc.postMessage`
(JSON terpotong, field tidak lengkap, id tidak valid, skema terlarang, kontrol
biner, > 1 MiB) — semuanya harus ditolak terstruktur oleh decoder wire
(`Incoming::Rejected`), aplikasi tetap hidup, dan tetap bisa ditutup normal
(exit 0).

Prasyarat: Xvfb, python-xlib, `cargo build -p nusa-e2e-lifecycle`.
Jalankan: python3 tests/e2e/ipc-malformed.py target/debug/nusa-e2e-lifecycle
"""
import os, subprocess, sys, time
from Xlib import X, display, protocol

binary = sys.argv[1]
LOG = "/tmp/nusa-e2e-ipc.log"
ERR = "/tmp/nusa-e2e-ipc.stderr"
TITLE = "Nusa Lifecycle"

xvfb = subprocess.Popen(["Xvfb", ":99", "-screen", "0", "800x600x24"],
                        stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
time.sleep(1)
app = None
errfile = None
try:
    d = display.Display(":99")
    root = d.screen().root
    WM_DELETE = d.intern_atom("WM_DELETE_WINDOW")
    WM_PROTOCOLS = d.intern_atom("WM_PROTOCOLS")
    NET_WM_NAME = d.intern_atom("_NET_WM_NAME")
    UTF8 = d.intern_atom("UTF8_STRING")

    def title(w):
        try:
            p = w.get_full_property(NET_WM_NAME, UTF8)
            if p and p.value:
                v = p.value
                return v.decode() if isinstance(v, bytes) else str(v)
            return w.get_wm_name()
        except Exception:
            return None

    def find(w):
        if title(w) == TITLE:
            return w
        try:
            children = w.query_tree().children
        except Exception:
            return None
        for c in children:
            r = find(c)
            if r:
                return r
        return None

    def wait_window():
        win = None
        deadline = time.time() + 60
        while time.time() < deadline:
            assert app.poll() is None, f"aplikasi keluar sendiri (kode {app.returncode})"
            win = find(root)
            if win:
                return win
            time.sleep(0.25)
        raise AssertionError("jendela tidak muncul dalam 60 dtk")

    def wait_log(prefix, timeout=60):
        deadline = time.time() + timeout
        while time.time() < deadline:
            assert app.poll() is None, f"aplikasi keluar sendiri (kode {app.returncode})"
            if os.path.exists(LOG):
                for line in open(LOG).read().splitlines():
                    if line.startswith(prefix):
                        return line
            time.sleep(0.2)
        isi = open(LOG).read() if os.path.exists(LOG) else "(kosong)"
        raise AssertionError(f"{prefix!r} tidak muncul dalam {timeout} dtk; log: {isi}")

    if os.path.exists(LOG):
        os.remove(LOG)
    if os.path.exists(ERR):
        os.remove(ERR)
    errfile = open(ERR, "wb")
    env = dict(os.environ, DISPLAY=":99", NUSA_E2E_LOG=LOG,
               NUSA_E2E_SCENARIO="ipc-malformed")
    app = subprocess.Popen([binary], env=env, stderr=errfile)
    win = wait_window()
    line = wait_log("e2e:ipc=alive")
    print(f"probe: {line}")
    assert line.startswith("e2e:ipc=alive result=sent:"), \
        f"probe gagal selesai: {line}"
    # Aplikasi masih hidup dan jendela masih ada setelah semua payload rusak.
    assert app.poll() is None, "aplikasi mati setelah payload rusak"
    assert find(root), "jendela hilang setelah payload rusak"
    # Tidak boleh ada panic di stderr.
    errfile.flush()
    err_text = open(ERR, "r", errors="replace").read()
    assert "panicked" not in err_text, f"panic di stderr:\n{err_text[-2000:]}"
    print("ok    ipc: payload rusak/oversize ditolak, aplikasi tetap hidup")
    # Tutup normal: shutdown yang rapi tetap bekerja setelah IPC rusak.
    ev = protocol.event.ClientMessage(window=win, client_type=WM_PROTOCOLS,
                                      data=(32, [WM_DELETE, X.CurrentTime, 0, 0, 0]))
    win.send_event(ev, event_mask=X.NoEventMask)
    d.flush()
    code = app.wait(timeout=15)
    assert code == 0, f"proses keluar dengan kode {code}, harus 0"
    print("ok    ipc: aplikasi masih bisa ditutup normal (exit 0)")
finally:
    if errfile is not None:
        errfile.close()
    if app is not None and app.poll() is None:
        app.kill()
    xvfb.kill()
