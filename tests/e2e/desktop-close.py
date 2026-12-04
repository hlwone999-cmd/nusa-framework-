#!/usr/bin/env python3
"""Uji E2E desktop (Linux/X11): menutup jendela lewat WM_DELETE_WINDOW harus
menghentikan proses dengan kode 0 dalam beberapa detik, walau ada interval dan
task yang masih aktif.

Prasyarat: Xvfb, python-xlib, `cargo build -p nusa-e2e-lifecycle`.
Jalankan: python3 tests/e2e/desktop-close.py target/debug/nusa-e2e-lifecycle
"""
import os, subprocess, sys, time
from Xlib import X, display, protocol

binary = sys.argv[1]
xvfb = subprocess.Popen(["Xvfb", ":97", "-screen", "0", "800x600x24"],
                        stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
time.sleep(1)
env = dict(os.environ, DISPLAY=":97", NUSA_DATA_DIR="/tmp/nusa-e2e-data")
app = subprocess.Popen([binary], env=env)
try:
    d = display.Display(":97")
    root = d.screen().root
    WM_DELETE = d.intern_atom("WM_DELETE_WINDOW")
    WM_PROTOCOLS = d.intern_atom("WM_PROTOCOLS")

    def find(w):
        name = w.get_wm_name()
        if name == "Nusa Lifecycle":
            return w
        for c in w.query_tree().children:
            r = find(c)
            if r:
                return r
        return None

    win = None
    for _ in range(100):
        win = find(root)
        if win:
            break
        time.sleep(0.1)
    assert win, "jendela tidak muncul"
    time.sleep(1.5)  # biarkan interval berjalan
    assert app.poll() is None, "aplikasi keluar sebelum ditutup"
    ev = protocol.event.ClientMessage(window=win, client_type=WM_PROTOCOLS,
                                      data=(32, [WM_DELETE, X.CurrentTime, 0, 0, 0]))
    win.send_event(ev, event_mask=X.NoEventMask)
    d.flush()
    t0 = time.time()
    code = app.wait(timeout=5)
    print(f"proses keluar dengan kode {code} dalam {time.time() - t0:.2f} dtk")
    assert code == 0
    print("ok    desktop: tutup jendela menghentikan aplikasi")
finally:
    if app.poll() is None:
        app.kill()
    xvfb.kill()
