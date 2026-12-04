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

    NET_WM_NAME = d.intern_atom("_NET_WM_NAME")
    UTF8 = d.intern_atom("UTF8_STRING")
    TITLE = "Nusa Lifecycle"

    def title(w):
        # GTK bisa hanya mengisi _NET_WM_NAME (UTF-8), bukan WM_NAME.
        try:
            p = w.get_full_property(NET_WM_NAME, UTF8)
            if p and p.value:
                v = p.value
                return v.decode() if isinstance(v, bytes) else str(v)
            return w.get_wm_name()
        except Exception:  # jendela hilang di tengah pencarian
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

    # Runner CI baru bisa lambat memulai proses WebKit: tunggu sampai 60 dtk.
    win = None
    deadline = time.time() + 60
    while time.time() < deadline:
        assert app.poll() is None, f"aplikasi keluar sendiri (kode {app.returncode})"
        win = find(root)
        if win:
            break
        time.sleep(0.25)
    assert win, "jendela tidak muncul dalam 60 dtk"
    print(f"jendela muncul setelah {60 - (deadline - time.time()):.1f} dtk")
    time.sleep(1.5)  # biarkan interval berjalan
    assert app.poll() is None, "aplikasi keluar sebelum ditutup"
    ev = protocol.event.ClientMessage(window=win, client_type=WM_PROTOCOLS,
                                      data=(32, [WM_DELETE, X.CurrentTime, 0, 0, 0]))
    win.send_event(ev, event_mask=X.NoEventMask)
    d.flush()
    t0 = time.time()
    code = app.wait(timeout=15)  # runner CI lambat: keluar normal ±4 dtk di sana
    print(f"proses keluar dengan kode {code} dalam {time.time() - t0:.2f} dtk")
    assert code == 0
    print("ok    desktop: tutup jendela menghentikan aplikasi")
finally:
    if app.poll() is None:
        app.kill()
    xvfb.kill()
